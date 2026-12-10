// 传输助手 · 一次构建，成品落 <项目根>/输出/
// 用法：node scripts/package.mjs              只出便携文件夹版
//       node scripts/package.mjs --setup      额外产 NSIS 安装版
//       node scripts/package.mjs --keep-deps  保留 target / node_modules（迭代时用）
import { execSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const out = resolve(root, '..', '输出')
const conf = JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8'))
const name = conf.productName
const version = conf.version
const withSetup = process.argv.includes('--setup')
const keepDeps = process.argv.includes('--keep-deps')

const toml = readFileSync(join(root, 'src-tauri/Cargo.toml'), 'utf8')
const crate = /\[package\][\s\S]*?name\s*=\s*"([^"]+)"/.exec(toml)?.[1]
const cargoVersion = /\[package\][\s\S]*?version\s*=\s*"([^"]+)"/.exec(toml)?.[1]

const SUBS = ['settings', 'db', 'backup', 'export', 'asset', 'log', 'resource', 'bin']

const pkgVersion = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).version
if (pkgVersion !== version || cargoVersion !== version) {
  console.error(
    `版本不一致：package.json ${pkgVersion} / tauri.conf.json ${version} / Cargo.toml ${cargoVersion}`,
  )
  process.exit(1)
}

console.log(`构建 ${name} v${version} …`)
execSync(withSetup ? 'pnpm tauri build' : 'pnpm tauri build --no-bundle', { cwd: root, stdio: 'inherit' })

const binDir = join(root, 'src-tauri/target/release')
const exe = [conf.mainBinaryName, name, crate]
  .filter(Boolean)
  .map((n) => join(binDir, `${n}.exe`))
  .find(existsSync)
if (!exe) throw new Error(`没找到裸 exe，检查 ${binDir}`)

rmSync(out, { recursive: true, force: true })
mkdirSync(out, { recursive: true })

let setupFile = null
if (withSetup) {
  const nsisDir = join(binDir, 'bundle/nsis')
  const candidate = readdirSync(nsisDir).find((f) => f.endsWith('-setup.exe'))
  if (!candidate) throw new Error('没找到 NSIS 安装包')
  cpSync(join(nsisDir, candidate), join(out, candidate))
  setupFile = candidate
}

const appDir = join(out, name)
mkdirSync(appDir, { recursive: true })
cpSync(exe, join(appDir, `${name}.exe`))

const data = join(appDir, 'data')
for (const sub of SUBS) mkdirSync(join(data, sub), { recursive: true })
writeFileSync(join(data, '.portable'), `portable ${version}\n`, 'utf8')

if (existsSync(join(root, 'resources'))) {
  cpSync(join(root, 'resources'), join(data, 'resource'), { recursive: true })
}

writeFileSync(
  join(data, '使用说明.txt'),
  [
    `${name} ${version} · 局域网文件共享`,
    '',
    '1. 双击「' + name + '.exe」启动。',
    '2. 在「共享目录」里添加要分享的文件夹，可单独设只读/可写和密码，密码随时可以取消。',
    '3. 手机连同一个 Wi-Fi，用浏览器打开「概览」里显示的地址，或直接扫二维码。',
    '4. 网页端可以上传文件，也可以点「上传文件夹」整个目录上传（保留目录结构）。',
    '   顶部搜索框按文件名搜索整个共享目录：空格分词、引号短语、* ? 通配符，regex: 开头用正则。',
    '   大文件不设程序上限（受磁盘、网络、浏览器限制）；上传会自动分批，下载支持断点续传；大目录每页 500 项、可点「加载更多」。',
    '5. 「同步文件夹」可以把对方共享的目录放到本机（比如桌面），两边自动同步。',
    '6. 默认不会自动开启服务；想自动开启，到「设置 → 启动」打开对应开关。',
    '7. 关闭程序，共享就停止。',
    '',
    '数据全部在 data 目录：',
    '  settings/settings.json  共享目录、端口、密码等配置',
    '  log/                    运行日志和访问日志（保留天数可在设置里改）',
    '  asset/                  临时文件（打包下载的 zip）',
    '',
    '升级：只替换 exe，data 目录原样保留。',
    '注意：请把整个文件夹一起移动；不要放在 C:\\Program Files 或网络盘里运行。',
    '第一次启动服务时 Windows 会弹防火墙提示，请勾选「专用网络」并允许。',
    '',
    '提示：程序未签名，Windows 可能提示「未知发布者」，选择「更多信息 → 仍要运行」。',
  ].join('\r\n'),
  'utf8',
)

// ---- 自检 ----
const rootEntries = readdirSync(resolve(root, '..')).filter((f) => f !== '.git')
const outEntries = readdirSync(out)
const appEntries = readdirSync(appDir)
const dataEntries = readdirSync(data)

if (rootEntries.length !== 2 || !rootEntries.includes('源码') || !rootEntries.includes('输出')) {
  throw new Error(`项目根不干净：${rootEntries.join('、')}`)
}
if (appEntries.length !== 2 || !appEntries.includes('data')) {
  throw new Error(`成品目录不干净：${appEntries.join('、')}`)
}
const missing = SUBS.filter((s) => !dataEntries.includes(s))
if (missing.length) throw new Error(`data 缺少目录：${missing.join('、')}`)

// ---- 清场 ----
const CLEAN = ['dist', '_dev', ...(keepDeps ? [] : ['src-tauri/target', 'node_modules'])]
for (const rel of CLEAN) {
  const target = join(root, rel)
  if (existsSync(target)) {
    rmSync(target, { recursive: true, force: true })
    console.log('已清理', rel)
  }
}

console.log('')
console.log('成品已生成：', appDir)
console.log('  便携版   ', name)
if (setupFile) console.log('  安装包   ', setupFile)
console.log('  输出条目 ', outEntries.join('、'))
