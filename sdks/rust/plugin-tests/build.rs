//! The examples' messages and the area calculator's client, from pact-plugins' protos, compiled by protox so
//! that no `protoc` is needed.

fn main() -> Result<(), Box<dyn std::error::Error>> {
  let files = protox::compile(["area_calculator.proto", "plugin.proto"], ["proto"])?;
  tonic_prost_build::configure()
    .build_server(false)
    .compile_fds(files)?;
  println!("cargo:rerun-if-changed=proto");
  Ok(())
}
