/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { defineConfig, loadEnv } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import fs from 'node:fs'
import path from 'node:path'

// https://vite.dev/config/
// Docker: VITE_API_TARGET=http://backend:3000；本地多实例由 dev 脚本注入
const apiTarget = process.env.VITE_API_TARGET || 'http://127.0.0.1:3000'
const frontendPort = Number(process.env.FRONTEND_PORT || process.env.VITE_PORT || 5173) || 5173
const isSymlinkNodeModules = (() => {
  try {
    return fs.lstatSync(path.resolve(__dirname, 'node_modules')).isSymbolicLink()
  } catch {
    return false
  }
})()
const viteCacheSubdir = isSymlinkNodeModules ? '.vite-opensource' : '.vite'

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '')

  return {
    cacheDir: `node_modules/${viteCacheSubdir}`,
    plugins: [
      {
        name: 'vite-plugin-deps-fallback',
        configureServer(server) {
          server.middlewares.use((req, res, next) => {
            if (req.url && req.url.includes(`/node_modules/${viteCacheSubdir}/deps/`)) {
              const cleanUrl = req.url.split('?')[0];
              const fileName = path.basename(cleanUrl);
              const depsDir = path.resolve(__dirname, `node_modules/${viteCacheSubdir}/deps`);
              const targetPath = path.join(depsDir, fileName);

              if (!fs.existsSync(targetPath)) {
                // 当请求已失效的旧哈希依赖 chunk 时，返回 504 Outdated Optimize Dep 触发客户端自动整页刷新，避免混用多套 React 实例
                res.statusCode = 504;
                res.statusMessage = 'Outdated Optimize Dep';
                res.end('Outdated Optimize Dep');
                return;
              }
              res.setHeader('Cache-Control', 'no-cache, no-store, must-revalidate');
            }
            next();
          });
        },
      },
      {
        name: 'vite-plugin-legal-static-pages',
        configureServer(server) {
          server.middlewares.use((req, res, next) => {
            if (req.url) {
              const [pathname, search] = req.url.split('?');
              if (pathname.startsWith('/legal/')) {
                const sub = pathname.replace(/^\/legal\//, '');
                let fileType = '';
                if (sub.startsWith('terms') || sub.startsWith('tos')) fileType = 'terms';
                else if (sub.startsWith('privacy')) fileType = 'privacy';

                if (fileType) {
                  const params = new URLSearchParams(search || '');
                  const requested = (params.get('lang') || '').toLowerCase();
                  const lang = sub.includes('_en')
                    ? 'en'
                    : requested
                      ? (requested.startsWith('zh') ? 'zh' : 'en')
                      : 'zh';
                  const staticFilePath = path.resolve(__dirname, `public/legal/${fileType}_${lang}.html`);
                  if (fs.existsSync(staticFilePath)) {
                    res.setHeader('Content-Type', 'text/html; charset=utf-8');
                    res.setHeader('Cache-Control', 'no-cache, no-store, must-revalidate');
                    res.end(fs.readFileSync(staticFilePath));
                    return;
                  }
                }
              }
            }
            next();
          });
        },
      },
      {
        name: 'vite-plugin-portal-proxy',
        configureServer(server) {
          server.middlewares.use((req, res, next) => {
            // 本地开发 1:1 对标生产 Nginx：门户根路径（含 / 与 /index.html）、关于、联系、多语言、博客、文档均优先走后端；
            // 仅 418（门户插件关闭或文档未静态化需回退 SPA）/ 502 / 503 / 504 / 网络异常时回退前端 React SPA。
            if (
              req.url &&
              (req.method === 'GET' || req.method === 'HEAD') &&
              req.headers['x-tb-spa-shell'] !== '1'
            ) {
              const qIdx = req.url.indexOf('?');
              const pathname = qIdx >= 0 ? req.url.slice(0, qIdx) : req.url;
              const rawSearch = qIdx >= 0 ? req.url.slice(qIdx + 1) : '';
              const suffix = rawSearch ? `?${rawSearch}` : '';
              const isViteVirtual = /(?:^|&)(?:html-proxy|import|direct|raw|url)(?:=|&|$)/.test(rawSearch);

              let backendPath: string | null = null;
              if ((pathname === '/' || pathname === '/index.html') && !isViteVirtual) {
                backendPath = `/portal-root${suffix}`;
              } else if (/^\/about(?:\/(?:index\.html)?)?$/.test(pathname)) {
                backendPath = `/portal-about${suffix}`;
              } else if (/^\/contact(?:\/(?:index\.html)?)?$/.test(pathname)) {
                backendPath = `/portal-contact${suffix}`;
              } else if (/^\/(?:zh|zh-TW|en|ja|ko|vi)(?:\/(?:index\.html|about(?:\/(?:index\.html)?)?|contact(?:\/(?:index\.html)?)?)?)?$/.test(pathname)) {
                backendPath = `/portal-lang${pathname}${suffix}`;
              } else if ((pathname === '/blog' || pathname === '/blog/' || pathname.startsWith('/blog/')) && !pathname.endsWith('.md')) {
                const sub = pathname.replace(/^\/blog\/?/, '');
                backendPath = (sub ? `/portal-blog/${sub}` : '/portal-blog') + suffix;
              } else if ((pathname === '/devdocs' || pathname === '/devdocs/' || pathname.startsWith('/devdocs/')) && !pathname.endsWith('.md')) {
                const sub = pathname.replace(/^\/devdocs\/?/, '');
                backendPath = (sub ? `/portal-devdocs/${sub}` : '/portal-devdocs') + suffix;
              }

              if (backendPath) {
                const forwardHeaders: Record<string, string> = {
                  accept: req.headers.accept || 'text/html',
                };
                if (req.headers.host) {
                  forwardHeaders['x-forwarded-host'] = req.headers.host;
                }
                const protoRaw = req.headers['x-forwarded-proto'];
                const proto = Array.isArray(protoRaw) ? protoRaw[0] : protoRaw;
                forwardHeaders['x-forwarded-proto'] = proto || 'http';
                if (req.headers['if-none-match']) {
                  forwardHeaders['if-none-match'] = String(req.headers['if-none-match']);
                }

                fetch(`${apiTarget}${backendPath}`, {
                  method: req.method,
                  redirect: 'manual',
                  headers: forwardHeaders,
                })
                  .then(async (r) => {
                    if (r.status === 418 || r.status === 502 || r.status === 503 || r.status === 504) {
                      next();
                      return;
                    }
                    if (r.status >= 300 && r.status < 400 && r.status !== 304) {
                      const loc = r.headers.get('location');
                      if (loc) {
                        res.statusCode = r.status;
                        res.setHeader('Location', loc);
                        res.end('');
                        return;
                      }
                    }
                    res.statusCode = r.status;
                    for (const h of ['content-type', 'vary', 'cache-control', 'etag', 'link', 'x-portal-render']) {
                      const val = r.headers.get(h);
                      if (val) res.setHeader(h, val);
                    }
                    if (r.status === 304 || req.method === 'HEAD') {
                      res.end('');
                      return;
                    }
                    res.end(await r.text());
                  })
                  .catch(() => next());
                return;
              }
            }
            next();
          });
        },
      },
      react(),
      tailwindcss(),
    ],
    define: {
      'import.meta.env.VITE_ENABLE_PLUGINS': JSON.stringify(
        env.VITE_ENABLE_PLUGINS ?? 'true'
      ),
    },
    resolve: {
      dedupe: ['react', 'react-dom', 'react-is', 'use-sync-external-store'],
    },
    server: {
      host: env.VITE_HOST || '127.0.0.1',
      ...(env.VITE_ALLOWED_HOSTS
        ? { allowedHosts: env.VITE_ALLOWED_HOSTS.split(',').map((h) => h.trim()).filter(Boolean) }
        : {}),
      port: frontendPort,
      strictPort: Boolean(process.env.FRONTEND_PORT || process.env.VITE_PORT),
      watch: {
        usePolling: true,  // Docker 挂载卷需要轮询监听文件变动
      },
      proxy: {
        // 仅按完整路径段匹配后端前缀，避免随机或自定义 admin_path（如 /v2nqqx）被前缀代理劫持返回 404
        '^/legal(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/api(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
          ws: true,
        },
        '^/v1(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '/favicon.ico': {
          target: apiTarget,
          changeOrigin: true,
        },
        '/.well-known/oauth-protected-resource': {
          target: apiTarget,
          changeOrigin: true,
        },
        '/.well-known/oauth-authorization-server': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/mcp(?:\\.md(?=[?#]|$)|[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
          configure: (proxy) => {
            proxy.on('proxyReq', (proxyReq, req) => {
              if (req.headers.host) {
                proxyReq.setHeader('X-Forwarded-Host', req.headers.host);
              }
              const forwarded = req.headers['x-forwarded-proto'];
              const proto = Array.isArray(forwarded) ? forwarded[0] : forwarded;
              proxyReq.setHeader('X-Forwarded-Proto', proto || 'http');
            });
          },
        },
        '^/v2(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/v1beta(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/anthropic(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/compatible-mode(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/compatible-api(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '/compatible/': {
          target: apiTarget,
          changeOrigin: true,
        },
        '/assets/icons/': {
          target: apiTarget,
          changeOrigin: true,
        },
        '/assets/token-marketing/': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/text-to-video(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/image-to-video(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/omni-video(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/draft-to-video(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/tasks(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/ent(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        // /home 站点门户页面代理到后端（历史 /home/models* 与 /home/docs* 由后端 301 收敛至顶级 /models* 与 /docs*）
        '^/home(?:[/?#].*|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        // 站点门户增强版公开页（/home-pro/devdocs 与 /home-pro/blog、旧 /home-pro/docs、/home-pro/guide 由前端 React 接管）
        '^/home-pro(?:[?#].*|/(?!docs(?:[/?#]|$)|guide(?:[/?#]|$)|devdocs(?:[/?#]|$)|blog(?:[/?#]|$)).*|/?$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/sitemap\\.xml(?:\\?|$)': {
          target: apiTarget,
          changeOrigin: true,
          rewrite: () => '/portal-sitemap.xml',
        },
        '^/robots\\.xml$|^/robots\\.txt(?:\\?|$)': {
          target: apiTarget,
          changeOrigin: true,
          rewrite: () => '/portal-robots.txt',
        },
        '^/llms(?:-full)?\\.txt(?:\\?|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/docs(?:\\/.*)?\\.md(?:\\?|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/models(?:\\/.*)?\\.md(?:\\?|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/(?:index|about|contact)\\.md(?:\\?|$)': {
          target: apiTarget,
          changeOrigin: true,
          rewrite: (p: string) => `/portal-md${p}`,
        },
        '^/blog(?:\\/.*)?\\.md(?:\\?|$)': {
          target: apiTarget,
          changeOrigin: true,
          rewrite: (p: string) =>
            p.startsWith('/blog.md')
              ? p.replace(/^\/blog\.md/, '/portal-blog/index.md')
              : p.replace(/^\/blog\//, '/portal-blog/'),
        },
        '^/portal-root(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/portal-published(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/devdocs(?:\\.md|/.*\\.md)(?:\\?|$)': {
          target: apiTarget,
          changeOrigin: true,
          rewrite: (path: string) =>
            path.startsWith('/devdocs.md')
              ? path.replace(/^\/devdocs\.md/, '/portal-devdocs/.md')
              : path.replace(/^\/devdocs/, '/portal-devdocs'),
        },
        '^/portal-pro(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        },
        '^/portal(?:-(?:about|contact|lang|devdocs|blog|md|sitemap\\.xml|robots\\.txt))?(?:[/?#]|$)': {
          target: apiTarget,
          changeOrigin: true,
        }
      }
    },
    optimizeDeps: {
      include: [
        'react',
        'react-dom',
        'react-dom/client',
        'react-router-dom',
        'react-is',
        'use-sync-external-store',
        'use-sync-external-store/shim',
        'use-sync-external-store/shim/with-selector',
        'antd',
        '@ant-design/icons',
        'dayjs',
        'zustand',
        'axios',
        'lucide-react',
        'recharts',
        'i18next',
        'react-i18next',
        'react-resizable',
        '@radix-ui/react-popover',
        '@radix-ui/react-dialog',
        '@radix-ui/react-dropdown-menu',
        '@radix-ui/react-select',
        '@radix-ui/react-slider',
        '@radix-ui/react-switch',
        '@radix-ui/react-tooltip',
        '@radix-ui/react-avatar',
        '@radix-ui/react-checkbox',
        'three',
        '@react-three/fiber',
        'html2canvas',
        'jspdf',
        'artplayer',
      ],
    },
    build: {
      assetsDir: 'static', // 避免默认的 assets 目录与前端路由 /assets 冲突，导致 Nginx 报 403
      chunkSizeWarningLimit: 1200,
      rolldownOptions: {
        output: {
          // Vite 8 (Rolldown) 原生分层拆包：高优先级锁定基础运行时与 UI 组件库，
          // 阻止 three / recharts 等低频重型库通过递归依赖反向捕获 react/scheduler 污染首屏 modulepreload，
          // 同时用 minSize 自动吸收小图标/共享微模块，消除百级碎片 HTTP 请求。
          codeSplitting: {
            minSize: 20_000,
            groups: [
              {
                name: 'react-vendor',
                test: /node_modules[\\/](react|react-dom|react-router|react-router-dom|@remix-run[\\/]router|scheduler|use-sync-external-store|zustand|axios|dayjs|i18next|react-i18next)[\\/]/,
                priority: 40,
              },
              {
                test: /[\\/]locales[\\/](?!zh\.json$)[^\\/]+\.json$/,
                name: (id) => `locale-${path.basename(id, '.json')}`,
                priority: 35,
                minSize: 0,
              },
              {
                name: 'ui-vendor',
                test: /node_modules[\\/](antd|@ant-design|@rc-component|rc-[a-z-]+|@radix-ui|lucide-react)[\\/]/,
                priority: 30,
              },
              {
                name: 'three-vendor',
                test: /node_modules[\\/](three|@react-three|camera-controls|three-mesh-bvh)[\\/]/,
                priority: 25,
              },
              {
                name: 'recharts-vendor',
                test: /node_modules[\\/](recharts|d3-[a-z-]+)[\\/]/,
                priority: 20,
              },
              {
                name: 'markdown-vendor',
                test: /node_modules[\\/](highlight\.js|rehype|remark|unified|micromark|mdast|hast|react-markdown|md-editor-rt|react-quill-new)[\\/]/,
                priority: 20,
              },
            ],
          },
        },
      },
    }
  }
})

