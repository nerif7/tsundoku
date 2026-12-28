import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { readFile } from "node:fs/promises";
import { join } from "node:path";

/**
 * Hanya untuk `npm run dev`: melayani /api dari folder dev-data/ (tidak masuk repo),
 * supaya tampilan bisa dicoba tanpa Worker dan tanpa R2.
 *   dev-data/tsundoku-terbaru.json  ← hasil "Export JSON" dari aplikasi Windows
 *   dev-data/covers/<hash>.<ext>    ← salinan folder covers\ di folder data
 */
function devData(): Plugin {
  const dir = join(import.meta.dirname, "dev-data");
  const types: Record<string, string> = {
    jpg: "image/jpeg", png: "image/png", webp: "image/webp", gif: "image/gif", avif: "image/avif",
  };
  return {
    name: "tsundoku-dev-data",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use(async (req, res, next) => {
        const path = (req.url ?? "").split("?")[0];
        try {
          if (path === "/api/snapshot") {
            res.setHeader("Content-Type", "application/json; charset=utf-8");
            res.end(await readFile(join(dir, "tsundoku-terbaru.json")));
            return;
          }
          // Saat dev, sampul kecil = sampul asli (pengecilan hanya di Worker).
          const m = path.match(/^\/api\/(?:covers|thumbs)\/([0-9a-f]{64})\.(jpg|png|webp|gif|avif)$/);
          if (m) {
            res.setHeader("Content-Type", types[m[2]]);
            res.end(await readFile(join(dir, "covers", `${m[1]}.${m[2]}`)));
            return;
          }
        } catch {
          res.statusCode = 404;
          res.end(JSON.stringify({ error: "Tidak ada di dev-data/." }));
          return;
        }
        next();
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), devData()],
  build: { target: "es2022" },
});
