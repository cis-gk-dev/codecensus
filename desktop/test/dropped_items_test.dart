import 'dart:io';

import 'package:codecensus_desktop/scan/dropped_items.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

void main() {
  late Directory temp;
  setUp(() => temp = Directory.systemTemp.createTempSync('dropped-'));
  tearDown(() => temp.deleteSync(recursive: true));

  Directory folder(String name) =>
      Directory(p.join(temp.path, name))..createSync();

  File file(String name) =>
      File(p.join(temp.path, name))..writeAsStringSync('x');

  test('one folder is selected', () async {
    final dir = folder('顧客資料');
    final outcome = await classifyDrop([dir.path]);
    expect((outcome as DroppedFolder).folder.path, dir.path);
  });

  test('a file is refused', () async {
    final outcome = await classifyDrop([file('a.txt').path]);
    expect((outcome as DropRefused).reason, DropRefusal.notAFolder);
  });

  test('a path that does not exist is refused as not a folder', () async {
    final outcome = await classifyDrop([p.join(temp.path, 'gone')]);
    expect((outcome as DropRefused).reason, DropRefusal.notAFolder);
  });

  test('several folders are refused', () async {
    final outcome = await classifyDrop([folder('a').path, folder('b').path]);
    expect((outcome as DropRefused).reason, DropRefusal.severalItems);
  });

  test('a folder together with a file is refused', () async {
    final outcome = await classifyDrop([folder('a').path, file('a.txt').path]);
    expect((outcome as DropRefused).reason, DropRefusal.severalItems);
  });

  test('nothing dropped means nothing happens', () async {
    expect(await classifyDrop(const []), isA<DroppedNothing>());
  });

  test('a symbolic link to a folder is a folder', () async {
    if (Platform.isWindows) return;
    final link = Link(p.join(temp.path, 'link'))..createSync(folder('a').path);
    expect(await classifyDrop([link.path]), isA<DroppedFolder>());
  });
}
