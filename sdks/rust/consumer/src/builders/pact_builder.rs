use std::fmt::{Debug, Formatter};
use std::panic::RefUnwindSafe;
use std::path::PathBuf;

use pact_models::interaction::Interaction;
use pact_models::pact::Pact;
use pact_models::sync_pact::RequestResponsePact;
use pact_models::v4::pact::V4Pact;
use pact_models::{Consumer, Provider};
use tracing::trace;

use super::interaction_builder::InteractionBuilder;
use crate::PACT_CONSUMER_VERSION;
use crate::mock_server::http_mock_server::ValidatingHttpMockServer;
use crate::prelude::*;

/// Builder for `Pact` objects.
///
/// ```
/// use pact_consumer::prelude::*;
/// use pact_consumer::*;
///
/// let pact = PactBuilder::new("Greeting Client", "Greeting Server")
///     .interaction("asks for a greeting", "", |mut i| {
///         i.request.path("/greeting/hello");
///         i.response
///             .header("Content-Type", "application/json")
///             .json_body(json_pattern!({ "message": "hello" }));
///         i
///     })
///     .build();
///
/// // The request method and response status default as follows.
/// assert_eq!(pact.interactions()[0].as_request_response().unwrap().request.method, "GET");
/// assert_eq!(pact.interactions()[0].as_request_response().unwrap().response.status, 200);
/// ```
pub struct PactBuilder {
  pact: Box<dyn Pact + Send + Sync + RefUnwindSafe>,
  output_dir: Option<PathBuf>,
}

impl PactBuilder {
  /// Create a new `PactBuilder`, specifying the names of the service consuming the API and the
  /// service providing it. A V3 pact, unless it is converted with `new_v4`.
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
    PactBuilder {
      pact: pact.boxed(),
      output_dir: None,
    }
  }

  /// Create a new `PactBuilder` for a V4 specification Pact.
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
    PactBuilder {
      pact: pact.boxed(),
      output_dir: None,
    }
  }

  /// Sets the output directory to write the contract to. Default: `PACT_OUTPUT_DIR`, else
  /// `target/pacts`, as pact_consumer's.
  pub fn with_output_dir<P: Into<PathBuf>>(&mut self, dir: P) -> &mut Self {
    self.output_dir = Some(dir.into());
    self
  }

  /// Add a new HTTP `Interaction` to the `Pact`. Needs to return a clone of the builder that is
  /// passed in.
  pub fn interaction<D, F>(&mut self, description: D, interaction_type: D, build_fn: F) -> &mut Self
  where
    D: Into<String>,
    F: FnOnce(InteractionBuilder) -> InteractionBuilder,
  {
    let interaction = InteractionBuilder::new(description.into(), interaction_type.into());
    let interaction = build_fn(interaction);
    if self.pact.is_v4() {
      self.push_interaction(&interaction.build_v4())
    } else {
      self.push_interaction(&interaction.build())
    }
  }

  /// Directly add a pre-built `Interaction` to our `Pact`. Normally it's easier to use
  /// `interaction` instead of this function.
  pub fn push_interaction(
    &mut self,
    interaction: &(dyn Interaction + Send + Sync + RefUnwindSafe),
  ) -> &mut Self {
    trace!("Adding interaction {:?}", interaction);
    self.pact.add_interaction(interaction).unwrap();
    self
  }

  /// Return the `Pact` we've built.
  pub fn build(&self) -> Box<dyn Pact + Send + Sync + RefUnwindSafe> {
    self.pact.boxed()
  }

  /// Sets the output directory to write the contract to.
  #[deprecated(note = "Use with_output_dir")]
  pub fn output_dir<D: Into<PathBuf>>(&mut self, dir: D) -> &mut Self {
    self.output_dir = Some(dir.into());
    self
  }
}

impl StartMockServer for PactBuilder {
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

impl Debug for PactBuilder {
  fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
    write!(f, "PactBuilder({:?}, {:?})", self.pact, self.output_dir)
  }
}
