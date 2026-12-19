// The host side of `flutter drive`, which runs integration tests in profile
// or release mode (`flutter test` runs them in debug mode only).
import 'package:integration_test/integration_test_driver.dart';

Future<void> main() => integrationDriver();
