import 'package:core/core.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shop/src/cart.dart';
import 'src/product_page.dart';

part 'main.g.dart';

void main() {
  runApp(const ProviderScope(child: ShopApp()));
}

class ShopApp extends StatelessWidget {
  const ShopApp({super.key});

  @override
  Widget build(BuildContext context) {
    final total = Money(100) + Money(250);
    return MaterialApp(
      title: total.cents > 300 ? 'Big shop' : 'Shop',
      home: const ProductPage(),
    );
  }
}
