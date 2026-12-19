#!/bin/bash
# ==============================================================================
#  TokensByte 零停机热更新脚本 (Zero-Downtime Hot Update)
#  版本: 1.31.0
#  更新日期: 2026-11-12
# ==============================================================================
#  功能:
#    - L1 前端静态资源热更新: 解压提取 dist 到版本目录，符号链接原子切换，不重启容器、无404
#    - L2 后端蓝绿热更新: backend-blue / backend-green 容器并行，leader锁防任务重跑，
#                       探测健康后 nginx -s reload 零丢包切流，旧槽位优雅排空后停止
#    - 秒级快速回滚: rollback backend 或 rollback frontend
#    - 退出热更新模式: reset (或 unbootstrap) 平滑切回 blue 单实例并清理热更新状态，便于执行数据库维护/升级
#    - 自动化与韧性自愈: 支持免密 sudo 自动提权；状态文件 (.hot-state) 缺失或外部 compose 扰动时自动探针自愈，拒绝服务罢工
#
#  用法:
#    ./hot-update.sh bootstrap [--tag <tag>]   首次接入/整体重建：重置为 blue 槽位 + baked 前端（会有一次短暂中断；deploy.sh 部署时已支持自动初始化）
#    ./hot-update.sh backend   [--tag <tag>] [--file x.tar]   后端蓝绿热更新（新槽位健康后切流，旧槽位优雅排空后停止）
#    ./hot-update.sh frontend  [--tag <tag>] [--file x.tar]   前端静态资源热更新（解压新版本，current 符号链接原子切换，不重启容器）
#    ./hot-update.sh all       [--tag <tag>] [--file x.tar]   先后端、再前端（API 只增不删，故后端先行）
#    ./hot-update.sh rollback [backend|frontend]   回滚（默认 backend）
#    ./hot-update.sh reset                     退出热更新模式：平滑切回 blue 单实例、清理 green 槽位与 .hot-state（数据库升级/维护前使用）
#    ./hot-update.sh status                    查看当前槽位 / 上游 / 前端版本
#
#  前置：离线包已传到部署目录（如 tokensbyte-backend-*.tar / tokensbyte-frontend-*.tar），或本地已加载镜像。
#  环境变量：HEALTH_TIMEOUT(秒,默认240) KEEP_RELEASES(默认5) SHUTDOWN_DRAIN_SECS(见 docker-compose.yml)
#
#  约束：
#    1. 迁移必须向后兼容（只加表/列/索引），否则旧槽位在重叠期会读写失败；
#    2. 退出热更新模式做数据库大版本/停机更新请先执行 `reset`；
#    3. 同一时刻只允许一个 hot-update.sh 在运行。
# ==============================================================================

set -euo pipefail
cd "$(dirname "$0")"

# 自动提权防呆：非 root 且系统具备免密 sudo 权限时自动提权，消除普通用户执行时的权限与锁文件拦截
if [ "$(id -u)" -ne 0 ]; then
    if command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then
        exec sudo "$0" "$@"
    fi
fi

_env_val() { grep -E "^$1=" .env 2>/dev/null | tail -1 | cut -d= -f2- | tr -d '"\r' || true; }
INSTANCE_NAME="${INSTANCE_NAME:-$(_env_val INSTANCE_NAME)}"
INSTANCE_NAME="${INSTANCE_NAME:-tokensbyte-ws}"
PROJECT_NAME="${PROJECT_NAME:-$INSTANCE_NAME}"
COMPOSE_FILE="${COMPOSE_FILE:-$(_env_val COMPOSE_FILE)}"
COMPOSE_FILE="${COMPOSE_FILE:-docker-compose.yml}"
export INSTANCE_NAME PROJECT_NAME COMPOSE_FILE

STATE_FILE=".hot-state"
UPSTREAM_DIR="nginx-upstream"
WEB_DIR="web"
HEALTH_TIMEOUT="${HEALTH_TIMEOUT:-240}"
KEEP_RELEASES="${KEEP_RELEASES:-5}"

BACKEND_IMAGE="${BACKEND_IMAGE:-$(_env_val BACKEND_IMAGE)}"
BACKEND_IMAGE="${BACKEND_IMAGE:-tokensbyte-backend:latest}"
BACKEND_IMAGE_BASE="${BACKEND_IMAGE%:*}"
BACKEND_IMAGE_TAG="${BACKEND_IMAGE##*:}"
[ "$BACKEND_IMAGE_BASE" = "$BACKEND_IMAGE_TAG" ] && BACKEND_IMAGE_TAG="latest"
[ -z "$BACKEND_IMAGE_BASE" ] && BACKEND_IMAGE_BASE="tokensbyte-backend"

FRONTEND_IMAGE="${FRONTEND_IMAGE:-$(_env_val FRONTEND_IMAGE)}"
FRONTEND_IMAGE="${FRONTEND_IMAGE:-tokensbyte-frontend:latest}"
FRONTEND_IMAGE_BASE="${FRONTEND_IMAGE%:*}"
FRONTEND_IMAGE_TAG="${FRONTEND_IMAGE##*:}"
[ "$FRONTEND_IMAGE_BASE" = "$FRONTEND_IMAGE_TAG" ] && FRONTEND_IMAGE_TAG="latest"
[ -z "$FRONTEND_IMAGE_BASE" ] && FRONTEND_IMAGE_BASE="tokensbyte-frontend"

# 支持环境变量 TAG 全局覆盖
if [ -n "${TAG:-}" ]; then
    BACKEND_IMAGE_TAG="$TAG"
    FRONTEND_IMAGE_TAG="$TAG"
    BACKEND_IMAGE="${BACKEND_IMAGE_BASE}:${TAG}"
    FRONTEND_IMAGE="${FRONTEND_IMAGE_BASE}:${TAG}"
fi

FRONTEND_CT="${INSTANCE_NAME}-frontend"

log() { echo "[hot-update] $*"; }
die() { echo "❌ $*" >&2; exit 1; }

command -v docker >/dev/null 2>&1 || die "未找到 docker"
docker compose version >/dev/null 2>&1 || die "未找到 docker compose v2"
[ -f "$COMPOSE_FILE" ] || die "当前目录缺少 $COMPOSE_FILE"

# 串行锁，防止并发发布
if command -v flock >/dev/null 2>&1; then
    exec 9>.hot-update.lock
    flock -n 9 || die "已有另一个 hot-update.sh 正在运行"
fi

dc() { docker compose -f "$COMPOSE_FILE" -p "$INSTANCE_NAME" --profile green "$@"; }

slot_service() { [ "$1" = "blue" ] && echo "backend" || echo "backend-green"; }
slot_container() { [ "$1" = "blue" ] && echo "${INSTANCE_NAME}-backend" || echo "${INSTANCE_NAME}-backend-green"; }
slot_image_var() { [ "$1" = "blue" ] && echo "BACKEND_IMAGE_BLUE" || echo "BACKEND_IMAGE_GREEN"; }
other_slot() { [ "$1" = "blue" ] && echo "green" || echo "blue"; }

container_running() { [ "$(docker inspect -f '{{.State.Running}}' "$1" 2>/dev/null || echo false)" = "true" ]; }

load_state() {
    if [ ! -f "$STATE_FILE" ]; then
        log "⚠️ 未检测到 $STATE_FILE，正在根据真实运行环境自动推导并自愈槽位状态..."
        local blue_ct green_ct
        blue_ct="$(slot_container blue)"
        green_ct="$(slot_container green)"

        if container_running "$green_ct"; then
            ACTIVE_SLOT=green
            ACTIVE_IMAGE="$(docker inspect -f '{{.Config.Image}}' "$green_ct" 2>/dev/null || true)"
            [ -z "$ACTIVE_IMAGE" ] && ACTIVE_IMAGE="${BACKEND_IMAGE}"
            PREV_SLOT=blue
            PREV_IMAGE="$(docker inspect -f '{{.Config.Image}}' "$blue_ct" 2>/dev/null || true)"
            write_upstream green
            save_state
            log "✅ [自愈] 自动确立活跃槽位: green ($ACTIVE_IMAGE)"
        elif container_running "$blue_ct"; then
            ACTIVE_SLOT=blue
            ACTIVE_IMAGE="$(docker inspect -f '{{.Config.Image}}' "$blue_ct" 2>/dev/null || true)"
            [ -z "$ACTIVE_IMAGE" ] && ACTIVE_IMAGE="${BACKEND_IMAGE}"
            PREV_SLOT=""
            PREV_IMAGE=""
            write_upstream blue
            save_state
            log "✅ [自愈] 自动确立活跃槽位: blue ($ACTIVE_IMAGE)"
        else
            log "⚠️ 未检测到运行中的后端容器，自动执行 bootstrap 建立基准..."
            cmd_bootstrap "$@"
            return
        fi
    fi
    # 严格键值解析，禁止直接 source 状态文件以防被篡改导致提权命令执行
    ACTIVE_SLOT=""
    ACTIVE_IMAGE=""
    PREV_SLOT=""
    PREV_IMAGE=""
    local _line _key _val
    while IFS= read -r _line || [ -n "$_line" ]; do
        _line="${_line%$'\r'}"
        case "$_line" in
            ""|\#*) continue ;;
            *=*)
                _key="${_line%%=*}"
                _val="${_line#*=}"
                ;;
            *) die "状态文件格式非法：$_line" ;;
        esac
        case "$_key" in
            ACTIVE_SLOT|PREV_SLOT)
                case "$_val" in
                    ""|blue|green) ;;
                    *) die "状态文件槽位非法：$_key=$_val" ;;
                esac
                ;;
            ACTIVE_IMAGE|PREV_IMAGE)
                case "$_val" in
                    *[!a-zA-Z0-9._:/@-]*) die "状态文件镜像名含非法字符：$_key" ;;
                esac
                ;;
            *) continue ;;
        esac
        printf -v "$_key" '%s' "$_val"
    done < "$STATE_FILE"
    : "${ACTIVE_SLOT:?状态文件损坏：缺少 ACTIVE_SLOT}"
}

save_state() {
    {
        echo "ACTIVE_SLOT=${ACTIVE_SLOT}"
        echo "ACTIVE_IMAGE=${ACTIVE_IMAGE:-}"
        echo "PREV_SLOT=${PREV_SLOT:-}"
        echo "PREV_IMAGE=${PREV_IMAGE:-}"
    } > "${STATE_FILE}.tmp"
    chmod 600 "${STATE_FILE}.tmp" 2>/dev/null || true
    mv -f "${STATE_FILE}.tmp" "$STATE_FILE"
}

write_upstream() {
    mkdir -p "$UPSTREAM_DIR"
    printf 'upstream tb_backend { server %s:3000; keepalive 256; }\n' "$(slot_service "$1")" > "$UPSTREAM_DIR/active.conf.tmp"
    mv -f "$UPSTREAM_DIR/active.conf.tmp" "$UPSTREAM_DIR/active.conf"
}

reload_nginx() {
    docker exec "$FRONTEND_CT" nginx -t >/dev/null 2>&1 && docker exec "$FRONTEND_CT" nginx -s reload >/dev/null 2>&1
}

wait_healthy() {
    local ct="$1" waited=0
    log "等待 $ct 健康（最长 ${HEALTH_TIMEOUT}s）..."
    while [ "$waited" -lt "$HEALTH_TIMEOUT" ]; do
        container_running "$ct" || { echo "容器 $ct 已退出，最近日志："; docker logs --tail 50 "$ct" 2>&1 || true; return 1; }
        if docker exec "$ct" wget -q -O /dev/null --tries=1 http://127.0.0.1:3000/api/health 2>/dev/null; then
            log "✅ $ct 健康"
            return 0
        fi
        sleep 2; waited=$((waited + 2))
    done
    echo "$ct 健康检查超时，最近日志："; docker logs --tail 50 "$ct" 2>&1 || true
    return 1
}

# 等待新槽位接管单例后台任务（旧槽位退出后释放 leader 锁）
wait_leader() {
    local ct="$1" waited=0
    while [ "$waited" -lt 90 ]; do
        if docker logs "$ct" 2>&1 | grep -q "已获得 leader 锁"; then
            log "✅ $ct 已接管单例后台任务"
            return 0
        fi
        sleep 3; waited=$((waited + 3))
    done
    log "⚠️  90s 内未在 $ct 日志中看到 leader 接管，请检查旧槽位是否已退出：docker logs $ct | grep WorkersLeader"
}

# 启动 $1 槽位（镜像 $2），健康后切流，再优雅停止另一个槽位
activate_slot() {
    local target="$1" image="$2" old svc old_svc ct old_ct prev_conf
    old="$(other_slot "$target")"
    svc="$(slot_service "$target")"; old_svc="$(slot_service "$old")"
    ct="$(slot_container "$target")"; old_ct="$(slot_container "$old")"

    log "启动 $target 槽位 ($svc)，镜像 $image"
    dc rm -sf "$svc" >/dev/null 2>&1 || true
    env IMAGE_PULL_POLICY=never "$(slot_image_var "$target")=$image" docker compose -f "$COMPOSE_FILE" -p "$INSTANCE_NAME" --profile green up -d --no-deps "$svc"

    if ! wait_healthy "$ct"; then
        dc rm -sf "$svc" >/dev/null 2>&1 || true
        die "新槽位未通过健康检查，已清理，线上流量不受影响"
    fi

    prev_conf="$(cat "$UPSTREAM_DIR/active.conf" 2>/dev/null || true)"
    write_upstream "$target"
    if ! reload_nginx; then
        [ -n "$prev_conf" ] && printf '%s\n' "$prev_conf" > "$UPSTREAM_DIR/active.conf"
        dc rm -sf "$svc" >/dev/null 2>&1 || true
        die "nginx 配置校验/重载失败，已恢复上游并清理新槽位，线上流量不受影响"
    fi
    log "✅ 流量已切到 $target"

    # nginx 旧 worker 会处理完在途请求后退出；稍等片刻再通知旧槽位优雅停机
    sleep 3
    if container_running "$old_ct"; then
        log "优雅停止旧槽位 $old ($old_svc)，排空在途请求..."
        dc stop "$old_svc" || log "⚠️  旧槽位停止返回非 0，请手动确认：docker ps"
    fi
    wait_leader "$ct"
}

newest_tar() {
    local prefix="$1"
    # 按时间降序查找匹配的 tar 或 tar.gz
    ls -1t "${prefix}"*.tar "${prefix}"*.tar.gz 2>/dev/null | head -1 || true
}

parse_file_arg() {
    TAR_FILE=""
    CUSTOM_TAG=""
    while [ $# -gt 0 ]; do
        case "$1" in
            --file) TAR_FILE="${2:-}"; shift 2 ;;
            --tag|-t) CUSTOM_TAG="${2:-}"; shift 2 ;;
            --image)
                local img_arg="${2:-}"
                if [[ "$img_arg" == *":"* ]]; then
                    CUSTOM_TAG="${img_arg##*:}"
                else
                    CUSTOM_TAG="$img_arg"
                fi
                shift 2
                ;;
            --*) die "未知参数: $1（支持 --tag <tag>、--image <image:tag> 或 --file <path.tar>）" ;;
            *) shift ;;
        esac
    done
    if [ -n "$CUSTOM_TAG" ]; then
        BACKEND_IMAGE_TAG="$CUSTOM_TAG"
        FRONTEND_IMAGE_TAG="$CUSTOM_TAG"
        BACKEND_IMAGE="${BACKEND_IMAGE_BASE}:${CUSTOM_TAG}"
        FRONTEND_IMAGE="${FRONTEND_IMAGE_BASE}:${CUSTOM_TAG}"
    fi
    export BACKEND_IMAGE FRONTEND_IMAGE
}

cmd_bootstrap() {
    parse_file_arg "$@"
    log "bootstrap：整体重建为 blue 槽位（会有一次短暂中断），请确认镜像已导入（或本地已就绪）"
    mkdir -p "$WEB_DIR/releases" "$UPSTREAM_DIR" "logs/backend" "logs/backend-green" "logs/frontend"
    write_upstream blue
    dc rm -sf backend-green >/dev/null 2>&1 || true

    # 远程仓库镜像：主动拉取最新构建（若离线断网则优雅复用本地缓存）
    if [[ "$BACKEND_IMAGE" == *"/"* ]]; then
        log "正在拉取最新后端镜像: $BACKEND_IMAGE ..."
        docker pull "$BACKEND_IMAGE" || true
    fi
    if [[ "$FRONTEND_IMAGE" == *"/"* ]]; then
        log "正在拉取最新前端镜像: $FRONTEND_IMAGE ..."
        docker pull "$FRONTEND_IMAGE" || true
    fi

    docker compose -f "$COMPOSE_FILE" -p "$INSTANCE_NAME" up -d --force-recreate
    wait_healthy "$(slot_container blue)" || die "blue 槽位未健康，请检查日志"
    # 前端容器启动入口会把镜像内置 dist 播种为 releases/baked；整体重建以镜像为准，因此 current 指回 baked
    local waited=0
    while [ ! -d "$WEB_DIR/releases/baked" ] && [ "$waited" -lt 5 ]; do sleep 1; waited=$((waited + 1)); done

    # 兼容兜底：若未自动生成 releases/baked（如宿主机权限或使用未改造的旧前端镜像），主动从容器内提取
    if [ ! -d "$WEB_DIR/releases/baked" ] || [ ! -f "$WEB_DIR/releases/baked/index.html" ]; then
        log "未检测到容器自动播种 releases/baked，正在尝试直接从前端容器提取静态资源..."
        mkdir -p "$WEB_DIR/releases/baked"
        if docker exec "$FRONTEND_CT" test -d /srv/web-baked 2>/dev/null; then
            docker cp "${FRONTEND_CT}:/srv/web-baked/." "$WEB_DIR/releases/baked/" 2>/dev/null || true
        elif docker exec "$FRONTEND_CT" test -d /usr/share/nginx/html 2>/dev/null; then
            docker cp "${FRONTEND_CT}:/usr/share/nginx/html/." "$WEB_DIR/releases/baked/" 2>/dev/null || true
        elif docker exec "$FRONTEND_CT" test -d /srv/web 2>/dev/null; then
            docker cp "${FRONTEND_CT}:/srv/web/." "$WEB_DIR/releases/baked/" 2>/dev/null || true
        fi
    fi

    if [ ! -d "$WEB_DIR/releases/baked" ] || [ ! -f "$WEB_DIR/releases/baked/index.html" ]; then
        echo "❌ 未能获取到前端静态资源，前端容器状态与日志：" >&2
        docker ps -a --filter "name=${FRONTEND_CT}" >&2
        docker logs --tail 30 "${FRONTEND_CT}" >&2 || true
        die "未找到 $WEB_DIR/releases/baked 或缺少 index.html，请检查前端镜像内容"
    fi

    # 检查前端容器 Nginx 是否支持动态上游 tb_backend
    if ! docker exec "$FRONTEND_CT" grep -q "tb_backend" /etc/nginx/conf.d/default.conf 2>/dev/null; then
        log "⚠️  提示：当前前端容器使用旧版 Nginx 配置（未包含 upstream tb_backend 动态切流与 /srv/web/current 映射）。"
        log "   静态资源已自动提取完成，但若需在生产中实现完全零停机的蓝绿切流与前端热更，"
        log "   请后续使用包含最新 Dockerfile 构建的 tokensbyte-frontend 镜像。"
    fi

    ln -sfn releases/baked "$WEB_DIR/current.tmp" && mv -Tf "$WEB_DIR/current.tmp" "$WEB_DIR/current"
    ACTIVE_SLOT=blue; ACTIVE_IMAGE="$(docker inspect -f '{{.Config.Image}}' "$(slot_container blue)")"; PREV_SLOT=""; PREV_IMAGE=""
    save_state
    log "✅ bootstrap 完成，后续可使用 ./hot-update.sh backend|frontend|all 零停机发布"
}

cmd_backend() {
    parse_file_arg "$@"
    load_state
    local active_ct target tarfile ts prev_id new_image new_id target_source_img
    active_ct="$(slot_container "$ACTIVE_SLOT")"
    container_running "$active_ct" || die "当前活跃槽位 $ACTIVE_SLOT ($active_ct) 未运行，请先排查或执行 bootstrap"

    tarfile="${TAR_FILE:-$(newest_tar "${BACKEND_IMAGE_BASE}")}"
    [ -z "$tarfile" ] && tarfile="$(newest_tar "tokensbyte-backend")"

    ts="$(date +%Y%m%d%H%M%S)"
    target="$(other_slot "$ACTIVE_SLOT")"

    # 先给当前运行镜像打回滚 tag，避免覆盖后失去引用
    prev_id="$(docker inspect -f '{{.Image}}' "$active_ct")"
    docker tag "$prev_id" "${BACKEND_IMAGE_BASE}:rollback-${ts}"

    target_source_img="${BACKEND_IMAGE_BASE}:${BACKEND_IMAGE_TAG}"

    if [ -n "$tarfile" ] && [ -f "$tarfile" ]; then
        log "加载离线包 $tarfile ..."
        docker load -i "$tarfile"
    else
        # 远程仓库镜像：主动拉取最新构建（若离线断网则优雅复用本地缓存）
        if [[ "$target_source_img" == *"/"* ]]; then
            log "正在检查并拉取最新后端镜像: $target_source_img ..."
            docker pull "$target_source_img" || true
        fi

        if docker image inspect "$target_source_img" >/dev/null 2>&1; then
            log "使用镜像 $target_source_img ..."
        elif docker image inspect "tokensbyte-backend:${BACKEND_IMAGE_TAG}" >/dev/null 2>&1; then
            BACKEND_IMAGE_BASE="tokensbyte-backend"
            target_source_img="${BACKEND_IMAGE_BASE}:${BACKEND_IMAGE_TAG}"
            log "使用本地已有镜像 $target_source_img ..."
        elif docker image inspect "${PROJECT_NAME}-backend:${BACKEND_IMAGE_TAG}" >/dev/null 2>&1; then
            BACKEND_IMAGE_BASE="${PROJECT_NAME}-backend"
            target_source_img="${BACKEND_IMAGE_BASE}:${BACKEND_IMAGE_TAG}"
            log "使用本地已有镜像 $target_source_img ..."
        elif docker image inspect "${BACKEND_IMAGE_BASE}:latest" >/dev/null 2>&1 && [ "$BACKEND_IMAGE_TAG" = "latest" ]; then
            log "使用本地已有最新镜像 ${BACKEND_IMAGE_BASE}:latest ..."
        else
            die "未找到后端离线包（如 tokensbyte-backend-*.tar / 可用 --file 指定），且本地/远程无可用镜像 ($target_source_img)"
        fi
    fi

    new_image="${BACKEND_IMAGE_BASE}:hot-${ts}"
    docker tag "$target_source_img" "$new_image"
    new_id="$(docker inspect -f '{{.Id}}' "$new_image")"
    [ "$new_id" != "$prev_id" ] || die "镜像与当前运行版本相同（ID一致），无需重复更新"

    activate_slot "$target" "$new_image"

    PREV_SLOT="$ACTIVE_SLOT"; PREV_IMAGE="${BACKEND_IMAGE_BASE}:rollback-${ts}"
    ACTIVE_SLOT="$target"; ACTIVE_IMAGE="$new_image"
    save_state
    log "✅ 后端热更新完成：活跃槽位 $ACTIVE_SLOT，镜像 $ACTIVE_IMAGE（旧槽位保留为已停止容器，可 rollback）"
}

cmd_backend_rollback() {
    load_state
    [ -n "${PREV_SLOT:-}" ] && [ -n "${PREV_IMAGE:-}" ] || die "没有可回滚的上一版本"
    local cur_slot="$ACTIVE_SLOT" cur_image="${ACTIVE_IMAGE:-}"
    log "回滚后端：$cur_slot -> $PREV_SLOT ($PREV_IMAGE)；迁移向后兼容，旧版可直接读写已迁移的库"
    activate_slot "$PREV_SLOT" "$PREV_IMAGE"
    ACTIVE_SLOT="$PREV_SLOT"; ACTIVE_IMAGE="$PREV_IMAGE"; PREV_SLOT="$cur_slot"; PREV_IMAGE="$cur_image"
    save_state
    log "✅ 后端已回滚到槽位 $ACTIVE_SLOT"
}

current_release() { basename "$(readlink "$WEB_DIR/current" 2>/dev/null || true)"; }

cmd_frontend() {
    parse_file_arg "$@"
    if [ ! -L "$WEB_DIR/current" ]; then
        log "⚠️ 未检测到 $WEB_DIR/current 软链接，自动初始化基准..."
        mkdir -p "$WEB_DIR/releases/baked"
        ln -sfn releases/baked "$WEB_DIR/current.tmp" && mv -Tf "$WEB_DIR/current.tmp" "$WEB_DIR/current"
    fi
    local tarfile ts rel cid d target_source_img
    tarfile="${TAR_FILE:-$(newest_tar "${FRONTEND_IMAGE_BASE}")}"
    [ -z "$tarfile" ] && tarfile="$(newest_tar "tokensbyte-frontend")"

    ts="$(date +%Y%m%d%H%M%S)"
    rel="$WEB_DIR/releases/$ts"
    target_source_img="$FRONTEND_IMAGE"

    if [ -n "$tarfile" ] && [ -f "$tarfile" ]; then
        log "加载前端离线包 $tarfile 并提取静态资源 ..."
        docker load -i "$tarfile"
    else
        # 远程仓库镜像：主动拉取最新构建（若离线断网则优雅复用本地缓存）
        if [[ "$target_source_img" == *"/"* ]]; then
            log "正在检查并拉取最新前端镜像: $target_source_img ..."
            docker pull "$target_source_img" || true
        fi

        if docker image inspect "$target_source_img" >/dev/null 2>&1; then
            log "从镜像 $target_source_img 提取静态资源 ..."
        elif docker image inspect "tokensbyte-frontend:${FRONTEND_IMAGE_TAG}" >/dev/null 2>&1; then
            target_source_img="tokensbyte-frontend:${FRONTEND_IMAGE_TAG}"
            log "从本地已有前端镜像 $target_source_img 提取静态资源 ..."
        elif docker image inspect "${PROJECT_NAME}-frontend:${FRONTEND_IMAGE_TAG}" >/dev/null 2>&1; then
            target_source_img="${PROJECT_NAME}-frontend:${FRONTEND_IMAGE_TAG}"
            log "从本地已有前端镜像 $target_source_img 提取静态资源 ..."
        else
            die "未找到前端离线包（如 tokensbyte-frontend-*.tar / 可用 --file 指定），且本地/远程无可用前端镜像 ($target_source_img)"
        fi
    fi

    mkdir -p "$rel"
    cid="$(docker create "$target_source_img")"
    if ! docker cp "$cid:/srv/web-baked/." "$rel/" 2>/dev/null; then
        docker cp "$cid:/usr/share/nginx/html/." "$rel/" 2>/dev/null || true
    fi
    docker rm -f "$cid" >/dev/null
    [ -f "$rel/index.html" ] || { rm -rf "$rel"; die "提取结果缺少 index.html（请确认镜像中包含 /srv/web-baked 或 /usr/share/nginx/html）"; }

    # 合入最近 2 个旧版本的 assets（不覆盖），避免打开着旧页面的用户请求旧 chunk 时 404
    for d in $(ls -1 "$WEB_DIR/releases" 2>/dev/null | grep -E '^[0-9]{14}$' | grep -v "^${ts}$" | sort -r | head -2); do
        if [ -d "$WEB_DIR/releases/$d/assets" ]; then
            mkdir -p "$rel/assets"
            cp -rn "$WEB_DIR/releases/$d/assets/." "$rel/assets/" 2>/dev/null || true
        fi
    done

    ln -sfn "releases/$ts" "$WEB_DIR/current.tmp" && mv -Tf "$WEB_DIR/current.tmp" "$WEB_DIR/current"
    log "✅ 前端已切换到 releases/$ts（无需重启容器）"

    # 仅保留最近 KEEP_RELEASES 个版本（baked 与当前版本永不删除）
    local keep_cur; keep_cur="$(current_release)"
    for d in $(ls -1 "$WEB_DIR/releases" 2>/dev/null | grep -E '^[0-9]{14}$' | sort -r | tail -n +$((KEEP_RELEASES + 1))); do
        [ "$d" = "$keep_cur" ] || rm -rf "$WEB_DIR/releases/$d"
    done
    log "ℹ️  若本次改动包含 nginx 配置，还需重建 frontend 容器：docker compose -f $COMPOSE_FILE -p $INSTANCE_NAME up -d --no-deps frontend（约 1 秒中断）"
}

cmd_frontend_rollback() {
    [ -L "$WEB_DIR/current" ] || die "未找到 $WEB_DIR/current"
    local cur prev
    cur="$(current_release)"
    prev="$(ls -1 "$WEB_DIR/releases" 2>/dev/null | grep -E '^[0-9]{14}$' | sort -r | grep -v "^${cur}$" | head -1 || true)"
    [ -n "$prev" ] || die "没有可回滚的前端版本"
    ln -sfn "releases/$prev" "$WEB_DIR/current.tmp" && mv -Tf "$WEB_DIR/current.tmp" "$WEB_DIR/current"
    log "✅ 前端已回滚：$cur -> $prev"
}

cmd_reset() {
    log "reset：正在退出热更新模式，平滑收敛回传统单实例 (blue) 模式..."
    local blue_ct green_ct active_id blue_id cur d
    blue_ct="$(slot_container blue)"
    green_ct="$(slot_container green)"

    # 1. 识别当前活跃后端镜像并对齐到默认 BACKEND_IMAGE，确保常规 docker compose up -d 保持当前运行版本
    active_id=""
    if container_running "$green_ct"; then
        active_id="$(docker inspect -f '{{.Image}}' "$green_ct" 2>/dev/null || true)"
    elif container_running "$blue_ct"; then
        active_id="$(docker inspect -f '{{.Image}}' "$blue_ct" 2>/dev/null || true)"
    fi
    if [ -n "$active_id" ]; then
        docker tag "$active_id" "$BACKEND_IMAGE" 2>/dev/null || true
    fi

    # 2. 确保默认 backend (blue) 容器以当前镜像运行并健康
    blue_id="$(docker inspect -f '{{.Image}}' "$blue_ct" 2>/dev/null || true)"
    if ! container_running "$blue_ct" || { [ -n "$active_id" ] && [ "$blue_id" != "$active_id" ]; }; then
        log "启动默认槽位 blue (backend)..."
        env IMAGE_PULL_POLICY=never BACKEND_IMAGE_BLUE="$BACKEND_IMAGE" docker compose -f "$COMPOSE_FILE" -p "$INSTANCE_NAME" up -d --no-deps backend
        wait_healthy "$blue_ct" || die "默认 backend (blue) 容器未通过健康检查，回退中止"
    fi

    # 3. 将 Nginx 上游恢复为默认 backend:3000 并重载
    write_upstream blue
    if container_running "$FRONTEND_CT"; then
        reload_nginx || log "⚠️  nginx reload 返回非 0，请检查 $FRONTEND_CT 状态"
    fi
    log "✅ Nginx 上游已恢复指向默认 backend:3000"

    # 4. 优雅停止并彻底清理 backend-green 容器
    if container_running "$green_ct"; then
        sleep 3
        log "优雅停止备用槽位 green (backend-green)，排空在途请求..."
        dc stop backend-green || true
        wait_leader "$blue_ct"
    fi
    dc rm -sf backend-green >/dev/null 2>&1 || true

    # 5. 前端静态资源目录收敛回 releases/baked（保留当前生效前端资产，且下次重建容器时可由镜像自动覆盖）
    if [ -L "$WEB_DIR/current" ]; then
        cur="$(current_release)"
        if [ -n "$cur" ] && [ "$cur" != "baked" ] && [ -f "$WEB_DIR/releases/$cur/index.html" ]; then
            log "同步当前前端版本 ($cur) 至 releases/baked ..."
            rm -rf "$WEB_DIR/releases/baked"
            cp -a "$WEB_DIR/releases/$cur" "$WEB_DIR/releases/baked"
        fi
        if [ -d "$WEB_DIR/releases/baked" ]; then
            ln -sfn releases/baked "$WEB_DIR/current.tmp" && mv -Tf "$WEB_DIR/current.tmp" "$WEB_DIR/current"
        fi
    fi
    for d in $(ls -1 "$WEB_DIR/releases" 2>/dev/null | grep -E '^[0-9]{14}$' || true); do
        rm -rf "$WEB_DIR/releases/$d"
    done

    # 6. 移除热更新状态文件并清理临时标签
    rm -f "$STATE_FILE"
    for t in $(docker images --format '{{.Repository}}:{{.Tag}}' "${BACKEND_IMAGE_BASE}" 2>/dev/null | grep -E ':(hot|rollback)-[0-9]{14}$' || true); do
        docker rmi "$t" >/dev/null 2>&1 || true
    done

    log "✅ 已退出热更新模式并恢复为传统单实例模式（.hot-state 与 backend-green 已清理）"
    log "ℹ️  现在可安全执行数据库维护升级、restore_pgsql.sh 或常规 docker compose up -d / down；后续如需重新启用热更新，执行 ./hot-update.sh bootstrap 即可"
}

cmd_status() {
    if [ -f "$STATE_FILE" ]; then
        echo "--- $STATE_FILE"; cat "$STATE_FILE"
    else
        local blue_ct green_ct
        blue_ct="$(slot_container blue)"
        green_ct="$(slot_container green)"
        if container_running "$green_ct"; then
            echo "--- $STATE_FILE (未落盘，推导槽位: green，将在执行 hot-update 时自动自愈)"
        elif container_running "$blue_ct"; then
            echo "--- $STATE_FILE (未落盘，推导槽位: blue，将在执行 hot-update 时自动自愈)"
        else
            echo "(无状态文件，当前为常规单实例模式 / 尚未 bootstrap)"
        fi
    fi
    echo "--- upstream"; cat "$UPSTREAM_DIR/active.conf" 2>/dev/null || echo "(无)"
    echo "--- web/current"; readlink "$WEB_DIR/current" 2>/dev/null || echo "(无)"
    echo "--- containers"
    docker ps -a --filter "name=${INSTANCE_NAME}-" --format 'table {{.Names}}\t{{.Status}}\t{{.Image}}'
}

main() {
    local cmd="${1:-}"; shift || true
    case "$cmd" in
        bootstrap) cmd_bootstrap "$@" ;;
        backend) cmd_backend "$@" ;;
        frontend) cmd_frontend "$@" ;;
        all) cmd_backend "$@"; cmd_frontend "$@" ;;
        rollback)
            case "${1:-backend}" in
                backend) cmd_backend_rollback ;;
                frontend) cmd_frontend_rollback ;;
                *) die "rollback 仅支持 backend|frontend" ;;
            esac ;;
        reset|unbootstrap) cmd_reset "$@" ;;
        status) cmd_status ;;
        *) sed -n '13,25p' "$0"; exit 1 ;;
    esac
}

main "$@"
