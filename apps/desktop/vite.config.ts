import { defineConfig } from "vite";

export default defineConfig({
  // Une seule cible : le WebView2 de Windows, tenu à jour par Microsoft.
  build: { target: "chrome140", assetsInlineLimit: 0, modulePreload: false },
});
