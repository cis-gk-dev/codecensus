import 'dart:async';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

import 'report_details.dart';

/// The four searchable tables of the details view.
enum DetailsTable { coverage, dependencies, runtimes, touchpoints }

/// Reads the report and answers table searches in a separate isolate, so
/// neither a 60 MB report nor a search over 100,000 rows runs on the UI
/// isolate.
///
/// The worker keeps its own copy of the rows and the text it searches. The
/// UI receives the typed [details] once and, for each search, only the
/// indices of the matching rows.
class DetailsWorker {
  DetailsWorker._(this.details, this._commands, this._replies, this._isolate);

  /// Starts a worker for the report at [reportJsonPath]. Completes once the
  /// report is parsed, or fails with the parse error.
  static Future<DetailsWorker> start(String reportJsonPath) async {
    final first = ReceivePort();
    final exited = ReceivePort();
    final isolate = await Isolate.spawn<(SendPort, String)>(_serve, (
      first.sendPort,
      reportJsonPath,
    ), onExit: exited.sendPort);
    final message = await Future.any<Object?>([
      first.first,
      exited.first.then((_) => 'worker exited before it replied'),
    ]);
    // Both ports have done their one job, whichever side answered first.
    first.close();
    exited.close();
    switch (message) {
      case (SendPort commands, ReportDetails details):
        final replies = ReceivePort();
        commands.send(replies.sendPort);
        return DetailsWorker._(details, commands, replies, isolate).._listen();
      case final String error:
        isolate.kill(priority: Isolate.immediate);
        throw FormatException(error);
      default:
        isolate.kill(priority: Isolate.immediate);
        throw StateError('unexpected worker message');
    }
  }

  final ReportDetails details;
  final SendPort _commands;
  final ReceivePort _replies;
  final Isolate _isolate;
  final _pending = <int, Completer<Int32List>>{};
  var _nextId = 0;

  void _listen() {
    _replies.listen((message) {
      final (int id, Int32List matches) = message as (int, Int32List);
      _pending.remove(id)?.complete(matches);
    });
  }

  /// Indices, in order, of the rows of [table] whose text contains [query]
  /// (case-insensitive). An empty query matches every row.
  Future<Int32List> filter(DetailsTable table, String query) {
    final id = _nextId++;
    final done = Completer<Int32List>();
    _pending[id] = done;
    _commands.send((id, table.index, query));
    return done.future;
  }

  /// Stops the worker. Pending searches never complete.
  void dispose() {
    _replies.close();
    _isolate.kill(priority: Isolate.immediate);
    _pending.clear();
  }
}

void _serve((SendPort, String) start) {
  final (toUi, path) = start;
  final ReportDetails details;
  try {
    details = ReportDetails.parse(File(path).readAsBytesSync());
  } on Object catch (e) {
    toUi.send(e is FormatException ? e.message : '$e');
    return;
  }
  final commands = ReceivePort();
  toUi.send((commands.sendPort, details));

  final tables = <DetailsTable, List<DetailsRow>>{
    DetailsTable.coverage: details.coverage.rows,
    DetailsTable.dependencies: details.dependencies.rows,
    DetailsTable.runtimes: details.runtimes,
    DetailsTable.touchpoints: details.touchpoints,
  };
  final haystacks = <DetailsTable, List<String>>{};
  late final SendPort replies;
  var haveReplies = false;
  commands.listen((message) {
    if (!haveReplies) {
      replies = message as SendPort;
      haveReplies = true;
      return;
    }
    final (int id, int tableIndex, String query) =
        message as (int, int, String);
    final table = DetailsTable.values[tableIndex];
    final needle = query.trim().toLowerCase();
    final text = haystacks[table] ??= [
      for (final r in tables[table]!) r.searchText,
    ];
    final matches = <int>[
      for (var i = 0; i < text.length; i++)
        if (text[i].contains(needle)) i,
    ];
    replies.send((id, Int32List.fromList(matches)));
  });
}
