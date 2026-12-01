import { defineConfig } from "vite";

export default defineConfig({
  // Relative base so the build works from any sub-path, including GitHub Pages
  // project sites and a local `file://` open.
  base: "./",
  server: {
    fs: {
      // `src/main.js` imports the wasm-pack output from `../wasm/pkg`.
      allow: [".."],
    },
  },
  build: {
    // The playground is published next to the mdBook output.
    outDir: "../docs/playground",
    emptyOutDir: true,
    target: "es2022",
    assetsInlineLimit: 0,
  },
});
