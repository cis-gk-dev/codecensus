import 'package:sqflite/sqflite.dart';

mixin Audited {
  final List<String> log = [];
  void record(String entry) => log.add(entry);
}

class Cart with Audited {
  final List<int> lines = [];

  void add(int cents) {
    if (cents <= 0) {
      throw ArgumentError('cents must be positive');
    }
    lines.add(cents);
    record('add');
  }

  int get total => lines.fold(0, (sum, c) => sum + c);

  Future<void> save(Database db) async {
    await db.insert('cart', {'total': total});
  }
}
