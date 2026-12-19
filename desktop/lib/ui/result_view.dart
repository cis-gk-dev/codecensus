import 'dart:io';

import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import '../scan/details_worker.dart';
import '../scan/report_summary.dart';
import 'details_view.dart';
import 'focus_ring.dart';
import 'privacy_text.dart';
import 'summary_view.dart';

enum _Mode { summary, details }

/// A finished scan: the summary for client staff, and the details for
/// information security staff behind the 詳細 toggle. The details are read
/// the first time they are asked for and kept while the summary shows.
class ResultView extends StatefulWidget {
  const ResultView({
    super.key,
    required this.summary,
    required this.outDir,
    required this.openLocation,
    this.startDetails = DetailsWorker.start,
    this.headingKey,
  });

  final ReportSummary summary;
  final Directory outDir;
  final LocationOpener openLocation;
  final DetailsStarter startDetails;

  /// On the summary's heading; see [SummaryView.headingKey].
  final Key? headingKey;

  @override
  State<ResultView> createState() => _ResultViewState();
}

class _ResultViewState extends State<ResultView> {
  _Mode _mode = _Mode.summary;
  bool _detailsOpened = false;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        PrivacyBanner(privacy: widget.summary.privacy),
        const SizedBox(height: 16),
        FocusRing(
          child: SegmentedButton<_Mode>(
            segments: [
              ButtonSegment(
                value: _Mode.summary,
                label: Text(l10n.viewSummary),
              ),
              ButtonSegment(
                value: _Mode.details,
                label: Text(l10n.viewDetails),
              ),
            ],
            selected: {_mode},
            showSelectedIcon: false,
            onSelectionChanged: (selection) => setState(() {
              _mode = selection.single;
              _detailsOpened |= _mode == _Mode.details;
            }),
          ),
        ),
        const SizedBox(height: 16),
        _Pane(
          shown: _mode == _Mode.summary,
          child: SummaryView(
            summary: widget.summary,
            outDir: widget.outDir,
            openLocation: widget.openLocation,
            headingKey: widget.headingKey,
          ),
        ),
        if (_detailsOpened)
          _Pane(
            shown: _mode == _Mode.details,
            child: DetailsView(
              outDir: widget.outDir,
              openLocation: widget.openLocation,
              start: widget.startDetails,
            ),
          ),
      ],
    );
  }
}

/// A view that is kept while it is hidden. Offstage hides it from the eye and
/// from a screen reader but not from the Tab key, so the focus is excluded
/// too: Tab never lands on a control nobody can see.
class _Pane extends StatelessWidget {
  const _Pane({required this.shown, required this.child});

  final bool shown;
  final Widget child;

  @override
  Widget build(BuildContext context) => ExcludeFocus(
    excluding: !shown,
    child: Offstage(offstage: !shown, child: child),
  );
}
