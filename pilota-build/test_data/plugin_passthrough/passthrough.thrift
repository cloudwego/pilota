struct PassthroughTest {
    // The configured key reaches the plugin, whose rename replaces the
    // IDL-name fallback.
    1: required string KeptName (test.rename = "wire_name"),
    // No annotation: the fallback rename still applies.
    2: required string FallbackName,
    // A key that is not configured is dropped as before.
    3: required string DroppedKey (other.key = "x"),
    // An explicit serde rename wins over the plugin's.
    4: required string Explicit (test.rename = "from_annotation", pilota.serde_attribute = "#[serde(rename = \"explicit\")]"),
}

exception KeptError {
    1: required string message,
}

// Annotations on the service itself, on method arguments (lowered into the
// generated args structs), and on throws fields reach plugins too.
service KeptService {
    void Ping(1: required string q (test.rename = "query")) throws (
        1: KeptError err (test.rename = "bad"),
    ),
} (test.rename = "svc")
