// pact-jvm's plugin DSL on the facade, with the engine, janus-plugin-bridge and the pinned pact plugins
// (staged plan S5.2f4, ADR 0118). A project of its own, which no release carries, so gRPC and protobuf
// are no dependency of the facade's or of its tests.
//
// Its tests need JANUS_PLUGIN_BRIDGE to name a built bridge, PACT_PLUGIN_DIR the pinned plugins
// (`.github/scripts/pact-plugins.sh`) and JANUS_AREA_CALCULATOR the bridge's `area_calculator` example. They
// are compiled wherever the SDK is built, and skipped where one is not set, unless JANUS_PLUGINS_REQUIRED
// is, as CI's `verifier-diff` job sets it.

plugins {
  java
  id("com.google.protobuf") version "0.9.5"
}

java {
  toolchain {
    languageVersion = JavaLanguageVersion.of(17)
  }
}

val protobufVersion = "4.32.0"
val grpcVersion = "1.75.0"

dependencies {
  testImplementation(project(":facade"))
  testImplementation(platform("org.junit:junit-bom:6.1.3"))
  testImplementation("org.junit.jupiter:junit-jupiter")
  testImplementation("org.junit.platform:junit-platform-testkit")
  testRuntimeOnly("org.junit.platform:junit-platform-launcher")
  testImplementation(platform("com.fasterxml.jackson:jackson-bom:2.22.4"))
  testImplementation("com.fasterxml.jackson.core:jackson-databind")
  testImplementation("com.google.protobuf:protobuf-java:$protobufVersion")
  testImplementation("io.grpc:grpc-protobuf:$grpcVersion")
  testImplementation("io.grpc:grpc-stub:$grpcVersion")
  testImplementation("io.grpc:grpc-netty:$grpcVersion")
  // What pact-plugins' own consumer tests use, which run here with their imports changed.
  testImplementation("org.hamcrest:hamcrest:3.0")
  testImplementation("org.apache.commons:commons-csv:1.10.0")
  testImplementation("org.apache.httpcomponents.client5:httpclient5-fluent:5.5")
  testImplementation("com.github.javafaker:javafaker:1.0.2") {
    exclude(group = "org.yaml")
  }
  testImplementation("org.yaml:snakeyaml:2.2")
}

protobuf {
  protoc {
    artifact = "com.google.protobuf:protoc:$protobufVersion"
  }
  plugins {
    create("grpc") {
      artifact = "io.grpc:protoc-gen-grpc-java:$grpcVersion"
    }
  }
  generateProtoTasks {
    all().configureEach {
      plugins {
        create("grpc") {
          option("@generated=omit")
        }
      }
    }
  }
}

// The engine is the one :sdk's tests drive, as for the facade's: JANUS_ENGINE, else this tree's build. A
// released engine is pinned before this one's plugin support, so these tests never use it.
val repoRoot: File = rootProject.projectDir.resolve("../..").canonicalFile
val engineName = if (System.getProperty("os.name").startsWith("Windows")) "janus-engine.exe" else "janus-engine"
val namedEngine: String? = System.getenv("JANUS_ENGINE")?.takeIf { it.isNotEmpty() }
val unset = listOf("JANUS_PLUGIN_BRIDGE", "PACT_PLUGIN_DIR", "JANUS_AREA_CALCULATOR")
  .filter { System.getenv(it).isNullOrEmpty() }
val available = unset.isEmpty()
if (!available && !System.getenv("JANUS_PLUGINS_REQUIRED").isNullOrEmpty()) {
  throw GradleException("JANUS_PLUGINS_REQUIRED is set, and ${unset.joinToString(" and ")} is not")
}

val pacts = layout.buildDirectory.dir("pacts")

fun Test.plugins() {
  // The local is what the closure holds, so the configuration cache can keep it.
  val run = available
  onlyIf("the bridge, the pinned plugins and the area calculator are named") { run }
  // pact-plugins' gRPC test names its proto by `../proto`.
  workingDir = layout.projectDirectory.dir("src/test/java").asFile
  environment("JANUS_ENGINE", namedEngine ?: repoRoot.resolve("target/debug/$engineName").path)
  if (available && namedEngine == null) {
    dependsOn(":sdk:buildEngine")
  }
  environment("RUST_LOG", System.getenv("RUST_LOG") ?: "warn")
  environment("PACT_DO_NOT_TRACK", "true")
  // The bridge and the plugins are outside Gradle's inputs, so these always run.
  outputs.upToDateWhen { false }
  systemProperty("pact.rootDir", pacts.get().asFile.path)
  systemProperty("janus.facade.pacts", layout.projectDirectory.dir("src/test/resources/pact-jvm").asFile.path)
  testLogging {
    events("passed", "skipped", "failed")
    exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
  }
}

tasks.test {
  plugins()
  useJUnitPlatform {
    // A `subject` is run by the test that expects it to fail, and `contracts` reads what the rest wrote.
    excludeTags("subject", "contracts")
  }
  val pactsDir = pacts.get().asFile
  doFirst { pactsDir.deleteRecursively() }
}

// S5.2f4's exit, once the tests have written their contracts: each is what `janus upgrade` writes from the
// pact pact-jvm wrote, and a provider verifies it through the bridge.
val checkContracts = tasks.register<Test>("checkContracts") {
  description = "Compares each contract with janus upgrade of pact-jvm's pact, and verifies the examples'."
  group = "verification"
  testClassesDirs = sourceSets["test"].output.classesDirs
  classpath = sourceSets["test"].runtimeClasspath
  plugins()
  useJUnitPlatform {
    includeTags("contracts")
  }
  dependsOn(tasks.test)
}

tasks.check {
  dependsOn(checkContracts)
}
