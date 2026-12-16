use std::future::Future;
use std::path::PathBuf;

use async_trait::async_trait;
use pact_models::interaction::Interaction;
use pact_models::pact::Pact;
use pact_models::sync_pact::RequestResponsePact;
use pact_models::v4::pact::V4Pact;
use pact_models::{Consumer, Provider};
use tracing::trace;

use super::interaction_builder::InteractionBuilder;
use crate::PACT_CONSUMER_VERSION;
use crate::mock_server::StartMockServerAsync;
use crate::mock_server::http_mock_server::ValidatingHttpMockServer;
use crate::prelude::*;

/// Async builder for `Pact` objects: an interaction's builder may be an async closure.
#[derive(Debug)]
pub struct PactBuilderAsync {
  pact: Box<dyn Pact + Send + Sync>,
  output_dir: Option<PathBuf>,
}

impl PactBuilderAsync {
  /// Create a new `PactBuilderAsync`, specifying the names of the service consuming the API and the
  /// service providing it.
  pub fn new<C, P>(consumer: C, provider: P) -> Self
  where
    C: Into<String>,
    P: Into<String>,
  {
    crate::util::install_crypto_provider();
    let mut pact = RequestResponsePact::default();
    pact.consumer = Consumer {
      name: consumer.into(),
    };
    pact.provider = Provider {
      name: provider.into(),
    };
    if let Some(version) = PACT_CONSUMER_VERSION {
      pact.add_md_version("consumer", version);
    }
    PactBuilderAsync {
      pact: pact.boxed(),
      output_dir: None,
    }
  }

  /// Create a new `PactBuilderAsync` for a V4 specification Pact.
  pub fn new_v4<C, P>(consumer: C, provider: P) -> Self
  where
    C: Into<String>,
    P: Into<String>,
  {
    crate::util::install_crypto_provider();
    let mut pact = V4Pact {
      consumer: Consumer {
        name: consumer.into(),
      },
      provider: Provider {
        name: provider.into(),
      },
      ..V4Pact::default()
    };
    if let Some(version) = PACT_CONSUMER_VERSION {
      pact.add_md_version("consumer", version);
    }
    PactBuilderAsync {
      pact: pact.boxed(),
      output_dir: None,
    }
  }

  /// Add a new HTTP `Interaction` to the `Pact`.
  pub async fn interaction<D, F, O>(&mut self, description: D, interaction_type: D, build_fn: F) -> &mut Self
  where
    D: Into<String>,
    F: FnOnce(InteractionBuilder) -> O,
    O: Future<Output = InteractionBuilder> + Send,
  {
    let interaction = InteractionBuilder::new(description.into(), interaction_type.into());
    let interaction = build_fn(interaction).await;
    if self.pact.is_v4() {
      self.push_interaction(&interaction.build_v4())
    } else {
      self.push_interaction(&interaction.build())
    }
  }

  /// Directly add a pre-built `Interaction` to our `Pact`.
  pub fn push_interaction(&mut self, interaction: &dyn Interaction) -> &mut Self {
    trace!("Adding interaction {:?}", interaction);
    self.pact.add_interaction(interaction).unwrap();
    self
  }

  /// Return the `Pact` we've built.
  pub fn build(&self) -> Box<dyn Pact + Send + Sync> {
    self.pact.boxed()
  }

  /// Sets the output directory to write the contract to.
  pub fn output_dir<D: Into<PathBuf>>(&mut self, dir: D) -> &mut Self {
    self.output_dir = Some(dir.into());
    self
  }
}

impl StartMockServer for PactBuilderAsync {
  fn start_mock_server(
    &self,
    catalog_entry: Option<&str>,
    mock_server_config: Option<MockServerConfig>,
  ) -> Box<dyn ValidatingMockServer> {
    ValidatingHttpMockServer::start(
      self.build(),
      self.output_dir.clone(),
      catalog_entry,
      mock_server_config,
    )
  }
}

#[async_trait]
impl StartMockServerAsync for PactBuilderAsync {
  async fn start_mock_server_async(
    &self,
    catalog_entry: Option<&str>,
    mock_server_config: Option<MockServerConfig>,
  ) -> Box<dyn ValidatingMockServer> {
    ValidatingHttpMockServer::start(
      self.build(),
      self.output_dir.clone(),
      catalog_entry,
      mock_server_config,
    )
  }
}
