resource "aws_db_instance" "ledger" {
  engine = "postgres"
}

resource "aws_sqs_queue" "orders" {}

resource "aws_cloudwatch_event_rule" "nightly" {
  schedule_expression = "cron(0 2 * * ? *)"
}

resource "aws_s3_bucket" "archive" {}

data "aws_caller_identity" "current" {}
