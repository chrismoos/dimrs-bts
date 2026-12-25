fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=../../proto/operations.proto");
    let console = svelterust_build::Config {
        root: std::fs::canonicalize("../../ui")?,
        ..Default::default()
    };
    svelterust_build::generate_with(console);
    tonic_prost_build::configure()
        .boxed(".iden.operations.v1.ConsoleUpdate.update.snapshot")
        .compile_protos(&["../../proto/operations.proto"], &["../../proto"])?;
    Ok(())
}
