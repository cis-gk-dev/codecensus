import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:http/http.dart' as http;

import 'cart.dart';

class ProductPage extends StatefulWidget {
  const ProductPage({super.key});

  @override
  State<ProductPage> createState() => _ProductPageState();
}

class _ProductPageState extends State<ProductPage> {
  final Cart cart = Cart();
  List<dynamic> items = [];

  Future<void> load() async {
    final response = await http.get(Uri.parse('https://shop.example/items'));
    if (response.statusCode == 200 && response.body.isNotEmpty) {
      setState(() => items = jsonDecode(response.body));
    } else {
      for (final item in items) {
        if (item == null) continue;
        cart.add(item as int);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: ListView(
        children: [for (final item in items) Text('$item')],
      ),
    );
  }
}
