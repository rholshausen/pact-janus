//! pact-plugins' `examples/csv/csv-consumer-rust` tests at d8d4230, on the facade: CSV bodies the CSV plugin
//! sets up, through `janus-plugin-bridge`, served by the engine's HTTP mock (ADR 0131). Changes are marked
//! `Janus:`.

mod support;

mod tests {
  use expectest::prelude::*;
  use fakeit::{datetime, name};
  use pact_consumer::prelude::*;
  use pact_consumer::mock_server::StartMockServerAsync;
  use pact_models::prelude::*;
  use rand::prelude::*;
  use regex::Regex;
  use serde_json::json;

  // Janus: the client is the crate's, as the example's own crate held it.
  use pact_janus_plugin_tests::csv_client::CsvClient;

  #[test_log::test(tokio::test(flavor = "multi_thread", worker_threads = 1))]
  async fn test_csv_client() {
    // Janus: skipped without the bridge and the plugins, and the contract checked once the mock is dropped.
    let Some(_recorded) = crate::support::recorded("CsvClient-CsvServer", "request for a report") else { return };

    let mut builder = PactBuilder::new_v4("CsvClient", "CsvServer")
      .using_plugin("csv", None).await;
    builder.interaction("request for a report", "", |mut i| async move {
        i.request.path("/reports/report001.csv");
        i.response
          .ok()
          .contents(ContentType::from("text/csv"), json!({
            "csvHeaders": false,
            "column:1": "matching(type,'Name')",
            "column:2": "matching(number,100)",
            "column:3": "matching(datetime, 'yyyy-MM-dd','2000-01-01')"
          })).await;
        i
      })
      .await;
    let csv_service = builder.start_mock_server_async(None, None)
      .await;

    let client = CsvClient::new(csv_service.url().clone());
    let data = client.fetch("report001.csv").await.unwrap();

    let columns: Vec<&str> = data.trim().split(",").collect();
    expect!(columns.get(0)).to(be_some().value(&"Name"));
    expect!(columns.get(1)).to(be_some().value(&"100"));
    let date = columns.get(2).unwrap();
    let re = Regex::new("\\d{4}-\\d{2}-\\d{2}").unwrap();
    expect!(re.is_match(date)).to(be_true());
  }

  #[test_log::test(tokio::test(flavor = "multi_thread", worker_threads = 1))]
  async fn test_post_csv() {
    // Janus: skipped without the bridge and the plugins, and the contract checked once the mock is dropped.
    let Some(_recorded) = crate::support::recorded("CsvClient-CsvServer", "request for to store a report") else { return };

    let mut builder = PactBuilder::new_v4("CsvClient", "CsvServer")
      .using_plugin("csv", None).await;
    builder.interaction("request for to store a report", "", |mut i| async move {
        i.request
          .path("/reports/report001.csv")
          .method("POST")
          .header("content-type", "text/csv")
          .contents(ContentType::from("text/csv"), json!({
            "csvHeaders": false,
            "column:1": "matching(type,'Name')",
            "column:2": "matching(number,100)",
            "column:3": "matching(datetime, 'yyyy-MM-dd','2000-01-01')"
          })).await;

        i.response.created();

        i
      })
      .await;
    let csv_service = builder.start_mock_server_async(None, None)
      .await;

    let client = CsvClient::new(csv_service.url().clone());
    // Janus: at least one row. With none, the CSV plugin finds no row to compare and fails the request
    // ("Could not read the actual content"), as it does under pact-jvm (sdks/jvm/plugin-tests' CsvClientTest).
    let rows = random::<u8>().max(1);
    let mut data = vec![];
    for _ in 0..rows {
      let num: u8 = random();
      let month = datetime::month().parse::<u8>().unwrap_or_default();
      let day = datetime::day().parse::<u8>().unwrap_or_default();
      data.push(vec![
        name::full(),
        num.to_string(),
        format!("{}-{:02}-{:02}", datetime::year(), month, day)
      ]);
    }

    let result = client.save("report001.csv", &data).await;

    expect!(result).to(be_ok().value(true));
  }
}
