resource "google_cloud_scheduler_job" "nightly" {
  schedule = "0 2 * * *"
}

resource "google_pubsub_topic" "events" {}
