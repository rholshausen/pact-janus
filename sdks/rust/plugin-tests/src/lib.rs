//! What pact-plugins' Rust consumer examples test, at d8d4230: their own code, which their tests, under
//! `tests/`, run against the facade's mocks (ADR 0131).

/// `examples/gRPC/area_calculator/consumer-rust`'s: the area calculator's messages and client.
pub mod area_calculator {
  tonic::include_proto!("area_calculator");
}

/// `examples/protobuf/protobuf-consumer-rust`'s: the plugin interface's messages.
pub mod plugin {
  tonic::include_proto!("io.pact.plugin");
}

/// `examples/csv/csv-consumer-rust`'s.
pub mod csv_client {
  use anyhow::anyhow;
  use csv::Writer;
  use reqwest::Url;

  pub struct CsvClient {
    pub url: Url,
  }

  impl CsvClient {
    pub fn new<S>(url: S) -> CsvClient
    where
      S: Into<Url>,
    {
      CsvClient { url: url.into() }
    }

    pub async fn fetch(&self, report: &str) -> anyhow::Result<String> {
      let client = reqwest::Client::new();
      client
        .get(self.url.join("/reports/")?.join(report)?)
        .send()
        .await?
        .text()
        .await
        .map_err(|err| anyhow!("Request for report failed - {}", err))
    }

    pub async fn save(&self, report: &str, data: &Vec<Vec<String>>) -> anyhow::Result<bool> {
      let mut wtr = Writer::from_writer(vec![]);
      for row in data {
        wtr.write_record(row)?;
      }

      let client = reqwest::Client::new();
      let response = client
        .post(self.url.join("/reports/")?.join(report)?)
        .header("content-type", "text/csv;charset=utf-8")
        .body(wtr.into_inner()?)
        .send()
        .await?;
      Ok(response.status().as_u16() == 201)
    }
  }
}
