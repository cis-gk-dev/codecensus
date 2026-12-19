// Starts a details worker for the report at the path in the first argument,
// disposes it and returns. A port left open would keep this process alive, so
// test/report_details_test.dart runs it and expects it to exit by itself.
import 'dart:io';

import 'package:codecensus_desktop/scan/details_worker.dart';

Future<void> main(List<String> args) async {
  final worker = await DetailsWorker.start(args.first);
  worker.dispose();
  stdout.writeln('disposed');
}
