import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import tailwindcss from "@tailwindcss/vite";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, URL } from "node:url";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

const PDFJS_ASSET_DIRS = ["wasm", "iccs", "cmaps", "standard_fonts"];

function pdfjsStaticAssetsPlugin() {
  const rootDir = fileURLToPath(new URL(".", import.meta.url));
  const pkgDir = path.join(rootDir, "node_modules", "pdfjs-dist");
  return {
    name: "copy-pdfjs-static-assets",
    configureServer(server) {
      server.middlewares.use("/pdfjs", (req, res, next) => {
        const clean = (req.url || "").split("?")[0].replace(/^\/+/, "");
        const [top, ...rest] = clean.split("/");
        if (!PDFJS_ASSET_DIRS.includes(top) || rest.length === 0) return next();
        const target = path.resolve(pkgDir, top, ...rest);
        if (!target.startsWith(pkgDir) || !fs.existsSync(target) || !fs.statSync(target).isFile()) {
          return next();
        }
        if (target.endsWith(".wasm")) res.setHeader("Content-Type", "application/wasm");
        else if (target.endsWith(".js") || target.endsWith(".mjs"))
          res.setHeader("Content-Type", "application/javascript");
        fs.createReadStream(target).pipe(res);
      });
    },
    writeBundle(options) {
      const outDir = options.dir ? path.resolve(options.dir) : path.join(rootDir, "build");
      for (const dir of PDFJS_ASSET_DIRS) {
        const src = path.join(pkgDir, dir);
        const dest = path.join(outDir, "pdfjs", dir);
        if (fs.existsSync(src)) {
          fs.cpSync(src, dest, { recursive: true });
        }
      }
    },
  };
}

export default defineConfig(async () => ({
  plugins: [vue(), tailwindcss(), pdfjsStaticAssetsPlugin()],
  resolve: {
    alias: {
      $lib: fileURLToPath(new URL("./src/lib", import.meta.url)),
      $src: fileURLToPath(new URL("./src", import.meta.url)),
    },
  },
  build: {
    outDir: "build",
    emptyOutDir: true,
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
}));
