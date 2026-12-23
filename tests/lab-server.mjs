// The page and the handshake server inside the lab's network.
import { serve } from "./server.mjs";

await serve({ page: true, host: "0.0.0.0", port: Number(process.argv[2]) });
console.log("ready");
