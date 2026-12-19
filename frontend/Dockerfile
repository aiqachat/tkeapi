ARG DOCKER_IMAGE_PREFIX=""
# Nginx Production Stage
FROM ${DOCKER_IMAGE_PREFIX}nginx:alpine-slim
# 静态资源以版本目录 + 符号链接组织：dist 烘焙在 /srv/web-baked，容器启动时播种为 /srv/web/releases/baked 并在 current 缺失时指向它；
# 热更新时 ./web 卷挂载到 /srv/web，由 hot-update.sh 原子切换 current
COPY dist /srv/web-baked
# 后端上游由 /etc/nginx/upstream/active.conf 声明：镜像内置默认指向 backend:3000，蓝绿热更新时由宿主机卷覆盖并 nginx -s reload 切换
RUN mkdir -p /etc/nginx/upstream \
    && echo 'upstream tb_backend { server backend:3000; keepalive 256; }' > /etc/nginx/upstream/active.conf \
    && printf 'add_header X-Content-Type-Options "nosniff" always;\nadd_header X-Frame-Options $tb_x_frame_options always;\nadd_header Referrer-Policy "strict-origin-when-cross-origin" always;\n' > /etc/nginx/security_headers.conf \
    && sed -i 's/worker_connections *[0-9]*;/worker_connections 65535;/' /etc/nginx/nginx.conf \
    && sed -i '1i worker_rlimit_nofile 65535;' /etc/nginx/nginx.conf
# Custom Nginx configuration for React router support
RUN echo 'include /etc/nginx/upstream/active.conf; \
    map $http_x_forwarded_proto $forwarded_proto { \
    default $http_x_forwarded_proto; \
    "" $scheme; \
    } \
    map $http_host $forwarded_host { \
    default $http_host; \
    "" $host; \
    } \
    map $http_x_real_ip $client_real_ip { \
    default $http_x_real_ip; \
    "" $remote_addr; \
    } \
    map $remote_addr $tb_fe_remote_private { \
    default 0; \
    "~^127\." 1; \
    "~^10\." 1; \
    "~^192\.168\." 1; \
    "~^172\.(1[6-9]|2[0-9]|3[0-1])\." 1; \
    "::1" 1; \
    "~^::ffff:(127\.|10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[0-1])\.)" 1; \
    "~^f[cd][0-9a-fA-F]{2}:" 1; \
    } \
    map $client_real_ip $tb_fe_client_private { \
    default 0; \
    "~^127\." 1; \
    "~^10\." 1; \
    "~^192\.168\." 1; \
    "~^172\.(1[6-9]|2[0-9]|3[0-1])\." 1; \
    "::1" 1; \
    "~^::ffff:(127\.|10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[0-1])\.)" 1; \
    "~^f[cd][0-9a-fA-F]{2}:" 1; \
    } \
    map "$tb_fe_remote_private:$tb_fe_client_private" $tb_fe_private_peer { \
    default 0; \
    "1:1" 1; \
    } \
    map $uri $tb_x_frame_options { \
    default "SAMEORIGIN"; \
    /api/v1/auth/oauth/wechat/callback ""; \
    /api/v1/user/bind/wechat/callback ""; \
    } \
    log_format frontend_log "$client_real_ip - $remote_user [$time_local] \"$request\" $status $body_bytes_sent \"$http_referer\" \"$http_user_agent\" \"$http_x_forwarded_for\""; \
    server { \
    listen 80; \
    server_tokens off; \
    include /etc/nginx/security_headers.conf; \
    gzip on; \
    gzip_min_length 1024; \
    gzip_comp_level 6; \
    gzip_types text/plain text/markdown text/css application/json application/javascript text/xml application/xml application/xml+rss text/javascript image/svg+xml; \
    gzip_vary on; \
    set_real_ip_from 127.0.0.1; \
    set_real_ip_from 10.0.0.0/8; \
    set_real_ip_from 172.16.0.0/12; \
    set_real_ip_from 192.168.0.0/16; \
    real_ip_header X-Forwarded-For; \
    real_ip_recursive on; \
    client_max_body_size 512m; \
    client_body_buffer_size 2m; \
    client_body_timeout 60s; \
    send_timeout 120s; \
    proxy_request_buffering off; \
    proxy_next_upstream off; \
    access_log /var/log/nginx/access.log frontend_log buffer=64k flush=5s; \
    # 模型广场唯一主收录入口 /models（服务端语义化 HTML 预渲染 + JSON-LD + .md 语料输出；需登录鉴权时返回 418 回退 @portal_spa；历史 /home/models* 与 /home-pro/models* 统一 301 收敛至 /models*）
    location = /home/models { \
    return 301 /models$is_args$args; \
    } \
    location ^~ /home/models/ { \
    rewrite ^/home/models/(.*)$ /models/$1 permanent; \
    } \
    location = /home-pro/models { \
    return 301 /models$is_args$args; \
    } \
    location ^~ /home-pro/models/ { \
    rewrite ^/home-pro/models/(.*)$ /models/$1 permanent; \
    } \
    location ^~ /home-pro/model/ { \
    rewrite ^/home-pro/model/(.*)$ /models/$1 permanent; \
    } \
    location = /models/ { \
    return 301 /models$is_args$args; \
    } \
    location = /models { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /models.md { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    location ^~ /models/ { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location /home-pro/guide { \
    include /etc/nginx/security_headers.conf; \
    add_header X-Robots-Tag "noindex, nofollow" always; \
    root /srv/web/current; \
    try_files $uri @portal_spa; \
    } \
    location /home-pro/docs { \
    include /etc/nginx/security_headers.conf; \
    add_header X-Robots-Tag "noindex, nofollow" always; \
    root /srv/web/current; \
    try_files $uri @portal_spa; \
    } \
    location /home-pro/devdocs { \
    include /etc/nginx/security_headers.conf; \
    add_header X-Robots-Tag "noindex, nofollow" always; \
    root /srv/web/current; \
    try_files $uri @portal_spa; \
    } \
    location /home-pro/blog { \
    include /etc/nginx/security_headers.conf; \
    add_header X-Robots-Tag "noindex, nofollow" always; \
    root /srv/web/current; \
    try_files $uri @portal_spa; \
    } \
    location = /blog/ { \
    return 301 /blog$is_args$args; \
    } \
    location = /blog { \
    proxy_pass http://tb_backend/portal-blog; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /blog.md { \
    proxy_pass http://tb_backend/portal-blog/index.md; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    location ^~ /blog/ { \
    proxy_pass http://tb_backend/portal-blog/; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /devdocs/ { \
    return 301 /devdocs$is_args$args; \
    } \
    location = /devdocs { \
    proxy_pass http://tb_backend/portal-devdocs; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /devdocs.md { \
    proxy_pass http://tb_backend/portal-devdocs/.md; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    location ^~ /devdocs/ { \
    proxy_pass http://tb_backend/portal-devdocs/; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    # API 文档主收录入口（服务端语义化 HTML 预渲染 + 预注水 + .md 原文输出；需登录鉴权时返回 418 回退 SPA）
    location = /docs/ { \
    return 301 /docs$is_args$args; \
    } \
    location = /docs { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /docs.md { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    location ^~ /docs/ { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /llms.txt { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    location = /llms-full.txt { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    # 其余门户路径代理到后端
    location ~ ^/home(/|$) { \
    proxy_pass http://tb_backend; \
    proxy_intercept_errors on; \
    error_page 418 = @portal_spa; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_connect_timeout 900s; \
    proxy_send_timeout 900s; \
    proxy_read_timeout 900s; \
    } \
    # 站点协议由后端直接输出静态 HTML 文件
    location ~ ^/legal(/|$) { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_connect_timeout 900s; \
    proxy_send_timeout 900s; \
    proxy_read_timeout 900s; \
    } \
    # 门户增强版开启时，根路径 /、/index.html、关于、联系由后端输出 HTML（静态开启且已编译直出静态页，否则动态实时渲染）；插件关闭返回 418 回退控制台。
    location = / { \
    proxy_pass http://tb_backend/portal-root; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /index.html { \
    if ($http_host = "frontend") { return 418; } \
    if ($http_x_tb_spa_shell = "1") { return 418; } \
    proxy_pass http://tb_backend/portal-root; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location ~ ^/about(?:/(?:index\.html)?)?$ { \
    rewrite ^ /portal-about break; \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location ~ ^/contact(?:/(?:index\.html)?)?$ { \
    rewrite ^ /portal-contact break; \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /index.md { \
    proxy_pass http://tb_backend/portal-md/index.md; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    location = /about.md { \
    proxy_pass http://tb_backend/portal-md/about.md; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    location = /contact.md { \
    proxy_pass http://tb_backend/portal-md/contact.md; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    } \
    # 门户其它语言的页面：/en/、/en/index.html、/en/about、/en/contact（静态优先，未编译动态渲染；插件关闭回退控制台）。
    location ~ ^/(zh|zh-TW|en|ja|ko|vi)(/|/index\.html|/about/?|/about/index\.html|/contact/?|/contact/index\.html)?$ { \
    rewrite ^/(.*)$ /portal-lang/$1 break; \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_intercept_errors on; \
    error_page 418 502 503 504 = @portal_spa; \
    } \
    location = /sitemap.xml { \
    proxy_pass http://tb_backend/portal-sitemap.xml; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    } \
    location = /robots.txt { \
    proxy_pass http://tb_backend/portal-robots.txt; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    } \
    location = /portal-published { \
    proxy_pass http://tb_backend/portal-published; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    } \
    # 静态页的 css / js / images 在门户目录 assets 下，经 /portal-pro 读出
    location /portal-pro/ { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_connect_timeout 900s; \
    proxy_send_timeout 900s; \
    proxy_read_timeout 900s; \
    } \
    # 前端 SPA 入口统一由 @portal_spa 直出 /srv/web/current/index.html（禁止缓存，避免与外部访问 /index.html 的门户路由冲突）
    location @portal_spa { \
    root /srv/web/current; \
    include /etc/nginx/security_headers.conf; \
    add_header Cache-Control "private, no-store" always; \
    add_header Vary "Host" always; \
    try_files /index.html =404; \
    } \
    # 其他路径保持原有前端SPA逻辑
    location / { \
    root /srv/web/current; \
    try_files $uri $uri/ @portal_spa; \
    } \
    location /assets/icons/ { \
    proxy_pass http://tb_backend; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_connect_timeout 900s; \
    proxy_send_timeout 900s; \
    proxy_read_timeout 900s; \
    } \
    location = /__tb_fe_runtime { \
    set $tb_probe_allow $tb_fe_private_peer; \
    if ($http_x_forwarded_for != "") { set $tb_probe_allow 0; } \
    if ($http_x_real_ip != "") { set $tb_probe_allow 0; } \
    include /tmp/tb-probe-auth.conf; \
    if ($tb_probe_allow = 0) { return 403; } \
    default_type application/json; \
    include /etc/nginx/security_headers.conf; \
    add_header Cache-Control "no-store"; \
    root /tmp; \
    try_files /tb-fe-runtime.json =404; \
    } \
    location ~ ^/api(/|$) { \
    proxy_pass http://tb_backend; \
    proxy_http_version 1.1; \
    proxy_set_header Connection ""; \
    proxy_set_header Host $forwarded_host; \
    proxy_set_header X-Real-IP $client_real_ip; \
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
    proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    proxy_set_header X-Forwarded-Host $forwarded_host; \
    proxy_set_header X-TB-Frontend-Id $hostname; \
    proxy_set_header X-TB-Frontend-Server nginx/$nginx_version; \
    proxy_buffering off; \
    proxy_cache off; \
    chunked_transfer_encoding on; \
    proxy_connect_timeout 900s; \
    proxy_send_timeout 900s; \
    proxy_read_timeout 900s; \
    } \
    location = /favicon.ico { \
        proxy_pass http://tb_backend; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Forwarded-Host $forwarded_host; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    } \
    location = /favicon.svg { \
        proxy_pass http://tb_backend; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Forwarded-Host $forwarded_host; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
    } \
    location ~ ^/mcp(\.md$|/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Forwarded-Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/v1(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/v2(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/compatible-mode(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/compatible-api(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location /compatible/ { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/anthropic(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/v1beta(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/text-to-video(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/image-to-video(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/omni-video(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/draft-to-video(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/tasks(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
    location ~ ^/ent(/|$) { \
        proxy_pass http://tb_backend; \
        proxy_http_version 1.1; \
        proxy_set_header Connection ""; \
        proxy_set_header Host $forwarded_host; \
        proxy_set_header X-Real-IP $client_real_ip; \
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for; \
        proxy_set_header X-Forwarded-Proto $forwarded_proto; \
        proxy_buffering off; \
        proxy_cache off; \
        chunked_transfer_encoding on; \
        proxy_connect_timeout 900s; \
        proxy_send_timeout 900s; \
        proxy_read_timeout 900s; \
    } \
}' > /etc/nginx/conf.d/default.conf

RUN cat <<'EOF' > /usr/local/bin/tb-fe-probe.sh && chmod +x /usr/local/bin/tb-fe-probe.sh
#!/bin/sh
STARTED_AT=$(date -u '+%Y-%m-%d %H:%M:%S (UTC)')
BOOT_ID=$(cat /proc/sys/kernel/random/boot_id 2>/dev/null | tr -d '\r\n"\\')
CONTAINER_ID=$(cat /etc/hostname 2>/dev/null | tr -d '\r\n"\\')
ARCH=$(uname -m 2>/dev/null | tr -d '\r\n"\\')
NGINX_VER=$(nginx -v 2>&1 | sed 's/.*nginx\///;s/[[:space:]].*//' | tr -d '\r\n"\\')
IS_DOCKER=false
if [ -e /.dockerenv ] || [ -e /run/.containerenv ]; then IS_DOCKER=true; fi
PROC_VER=$(cat /proc/version 2>/dev/null | tr '\r\n\t' '   ' | tr -d '"\\')
OS_REL=$(cat /proc/sys/kernel/osrelease 2>/dev/null | tr -d '\r\n"\\')
HOST_CORES=$(grep -c '^processor' /proc/cpuinfo 2>/dev/null)
[ -z "$HOST_CORES" ] && HOST_CORES=0
LAST_WEB_LINK=""
WEB_KB=0

cg_v2_file() {
  f="$1"
  rel=$(awk -F'::/' '/^0::\//{print $2; exit}' /proc/self/cgroup 2>/dev/null | sed 's|^/||')
  if [ -n "$rel" ] && [ -e "/sys/fs/cgroup/$rel/$f" ]; then
    echo "/sys/fs/cgroup/$rel/$f"
  else
    echo "/sys/fs/cgroup/$f"
  fi
}

read_cg_cpu_usec() {
  p=$(cg_v2_file cpu.stat)
  if [ -r "$p" ]; then
    u=$(awk '$1=="usage_usec"{print $2; exit}' "$p" 2>/dev/null)
    if [ -n "$u" ]; then echo "$u"; return; fi
  fi
  for p1 in /sys/fs/cgroup/cpuacct/cpuacct.usage /sys/fs/cgroup/cpu,cpuacct/cpuacct.usage; do
    if [ -r "$p1" ]; then
      ns=$(cat "$p1" 2>/dev/null | tr -d '\r\n ')
      if [ -n "$ns" ]; then echo $((ns / 1000)); return; fi
    fi
  done
  echo 0
}

read_host_cpu() {
  awk '/^cpu /{
    u=$2+$3+$4+$7+$8+$9;
    t=u+$5+$6;
    print u, t;
    exit
  }' /proc/stat 2>/dev/null
}

write_snapshot() {
  b_delta="$1"; t_delta="$2"; cg_delta="$3"; sample_us="$4"
  cur_link=$(readlink /srv/web/current 2>/dev/null || echo "baked")
  if [ "$cur_link" != "$LAST_WEB_LINK" ] || [ "$WEB_KB" -eq 0 ]; then
    kb=$(du -skL /srv/web/current 2>/dev/null | awk '{print $1}')
    [ -n "$kb" ] && WEB_KB="$kb"
    LAST_WEB_LINK="$cur_link"
  fi
  uptime_s=$(awk '{printf "%.0f", $1}' /proc/uptime 2>/dev/null)
  mem_total=$(awk '/^MemTotal:/{print $2; exit}' /proc/meminfo 2>/dev/null)
  mem_avail=$(awk '/^MemAvailable:/{print $2; exit}' /proc/meminfo 2>/dev/null)
  p_cpu_max=$(cg_v2_file cpu.max)
  cg_cpu_max=$(cat "$p_cpu_max" 2>/dev/null | tr -d '\r\n"\\')
  cg_cfs_q=$(cat /sys/fs/cgroup/cpu/cpu.cfs_quota_us 2>/dev/null | tr -d '\r\n"\\')
  cg_cfs_p=$(cat /sys/fs/cgroup/cpu/cpu.cfs_period_us 2>/dev/null | tr -d '\r\n"\\')
  p_mem_max=$(cg_v2_file memory.max)
  cg_mem_max=$(cat "$p_mem_max" 2>/dev/null | tr -d '\r\n"\\')
  [ -z "$cg_mem_max" ] && cg_mem_max=$(cat /sys/fs/cgroup/memory/memory.limit_in_bytes 2>/dev/null | tr -d '\r\n"\\')
  p_mem_cur=$(cg_v2_file memory.current)
  cg_mem_cur=$(cat "$p_mem_cur" 2>/dev/null | tr -d '\r\n"\\')
  [ -z "$cg_mem_cur" ] && cg_mem_cur=$(cat /sys/fs/cgroup/memory/memory.usage_in_bytes 2>/dev/null | tr -d '\r\n"\\')
  p_mem_stat=$(cg_v2_file memory.stat)
  cg_inact=$(awk '$1=="inactive_file"{print $2; exit}' "$p_mem_stat" 2>/dev/null)
  [ -z "$cg_inact" ] && cg_inact=$(awk '$1=="total_inactive_file"||$1=="inactive_file"{print $2; exit}' /sys/fs/cgroup/memory/memory.stat 2>/dev/null)
  df_out=$(df -Pk /srv/web 2>/dev/null | awk 'NR==2{print $2, $3}')
  d_tot=$(echo "$df_out" | awk '{print $1}')
  d_used=$(echo "$df_out" | awk '{print $2}')

  cat <<JSON > /tmp/tb-fe-runtime.json.tmp
{"boot_id":"${BOOT_ID}","container_id":"${CONTAINER_ID}","is_docker":${IS_DOCKER},"nginx_version":"${NGINX_VER}","arch":"${ARCH}","started_at":"${STARTED_AT}","uptime_secs":${uptime_s:-0},"proc_version":"${PROC_VER}","osrelease":"${OS_REL}","host_cpu_cores":${HOST_CORES:-0},"host_cpu_busy_delta":${b_delta:-0},"host_cpu_total_delta":${t_delta:-0},"cg_cpu_max":"${cg_cpu_max}","cg_cfs_quota":"${cg_cfs_q}","cg_cfs_period":"${cg_cfs_p}","cg_cpu_usec_delta":${cg_delta:-0},"sample_usec":${sample_us:-0},"mem_total_kb":${mem_total:-0},"mem_avail_kb":${mem_avail:-0},"cg_mem_max":"${cg_mem_max}","cg_mem_cur":"${cg_mem_cur}","cg_mem_inactive_file":"${cg_inact:-0}","disk_total_kb":${d_tot:-0},"disk_used_kb":${d_used:-0},"web_bundle_kb":${WEB_KB:-0}}
JSON
  mv -f /tmp/tb-fe-runtime.json.tmp /tmp/tb-fe-runtime.json
}

write_snapshot 0 0 0 0
while true; do
  c0=$(read_host_cpu)
  b0=$(echo "$c0" | awk '{print $1}')
  t0=$(echo "$c0" | awk '{print $2}')
  u0=$(read_cg_cpu_usec)
  sleep 1
  c1=$(read_host_cpu)
  b1=$(echo "$c1" | awk '{print $1}')
  t1=$(echo "$c1" | awk '{print $2}')
  u1=$(read_cg_cpu_usec)
  bd=$(( ${b1:-0} - ${b0:-0} ))
  td=$(( ${t1:-0} - ${t0:-0} ))
  ud=$(( ${u1:-0} - ${u0:-0} ))
  [ "$bd" -lt 0 ] && bd=0
  [ "$td" -lt 0 ] && td=0
  [ "$ud" -lt 0 ] && ud=0
  write_snapshot "$bd" "$td" "$ud" 1000000
  sleep 4
done
EOF

RUN cat <<'EOF' > /usr/local/bin/tb-fe-entrypoint.sh && chmod +x /usr/local/bin/tb-fe-entrypoint.sh
#!/bin/sh
set -e
mkdir -p /srv/web/releases
rm -rf /srv/web/releases/baked
cp -a /srv/web-baked /srv/web/releases/baked
[ -e /srv/web/current ] || ln -s releases/baked /srv/web/current
[ -s /etc/nginx/upstream/active.conf ] || echo 'upstream tb_backend { server backend:3000; keepalive 256; }' > /etc/nginx/upstream/active.conf
BODY_LIMIT="${CLIENT_MAX_BODY_SIZE:-50m}"
case "$BODY_LIMIT" in
  ''|*[!0-9kmgMGTK]*) BODY_LIMIT="50m" ;;
esac
sed -i "s/client_max_body_size [0-9]*[kmgMGTK]*;/client_max_body_size ${BODY_LIMIT};/" /etc/nginx/conf.d/default.conf
: > /tmp/tb-probe-auth.conf
if [ -n "${FRONTEND_PROBE_KEY:-}" ]; then
  KEY_SAFE=$(printf '%s' "$FRONTEND_PROBE_KEY" | tr -d '"\\\r\n$')
  if [ -n "$KEY_SAFE" ]; then
    printf 'set $tb_probe_allow 0;\nif ($http_x_tb_probe_key = "%s") { set $tb_probe_allow 1; }\n' "$KEY_SAFE" > /tmp/tb-probe-auth.conf
  fi
fi
/usr/local/bin/tb-fe-probe.sh >/dev/null 2>&1 &
exec nginx -g 'daemon off;'
EOF

EXPOSE 80
# 启动前播种：空卷或首次挂载时补齐 baked 版本、current 链接与默认上游声明，保证旧部署方式（无脚本）也能直接启动
CMD ["/usr/local/bin/tb-fe-entrypoint.sh"]
