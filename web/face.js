// Loads the program that follows a face, in a worker. It is written in Rust: crates/tz-face.
import init from "./tz_face.js";
init().catch((error) => {
  console.warn(error);
  postMessage(null);
});
