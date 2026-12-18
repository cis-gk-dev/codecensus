resource "aws_db_instance" "ledger_internal" {
  identifier = "ledger-prod-internal"
  password   = "S3cretPassw0rd"
}
