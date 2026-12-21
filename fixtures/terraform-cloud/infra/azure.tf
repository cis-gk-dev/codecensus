resource "azurerm_servicebus_queue" "jobs" {}

resource "azurerm_automation_schedule" "cleanup" {}
