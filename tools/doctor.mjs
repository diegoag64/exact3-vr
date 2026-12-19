// Local diagnostics only. No downloads, device calls or persistent settings.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import { homedir } from "node:os";

const windows = process.platform === "win32";
const binary = name => name + (windows ? ".exe" : "");
const file = path => !!path && statSync(path,{throwIfNoEntry:false})?.isFile();
function newest(root, pattern) {
  if (!root || !existsSync(root)) return;
  const name = readdirSync(root).filter(n=>pattern.test(n)).sort((a,b)=>a.localeCompare(b,"en",{numeric:true})).at(-1);
  return name && join(root,name);
}

export function androidPlatform(sdk) {
  return newest(join(sdk,"platforms"),/^android-\d+(\.\d+)*$/);
}

export function pins(manifests) {
  const revisions = new Map();
  for (const path of manifests) {
    const source = readFileSync(path,"utf8");
    for (const line of source.split(/\r?\n/)) {
      const repository = line.match(/git\s*=\s*"https:\/\/github.com\/(expo\/exact|diegoag64\/exact3-vr)\.git"/)?.[1];
      if (!repository || line.trimStart().startsWith("#")) continue;
      const hash = line.match(/rev\s*=\s*"([0-9a-f]{40})"/)?.[1];
      if (!hash || (revisions.has(repository) && revisions.get(repository) !== hash))
        throw Error("Missing or mixed revision for " + repository + " in " + path);
      revisions.set(repository,hash);
    }
  }
  if (!revisions.has("expo/exact")) throw Error("No Exact3 revision found");
  return Object.fromEntries(revisions);
}

function output(...cmd) {
  try {
    const p = Bun.spawnSync(cmd,{windowsHide:true,timeout:10000,env:{...process.env}});
    if (p.exitCode === 0) return p.stdout.toString().trim();
  } catch {}
  return "";
}

const folder = path => statSync(path,{throwIfNoEntry:false})?.isDirectory();
const first = paths => paths.find(folder);

// Android Studio and Homebrew install locations on a Mac.
function macAndroid(home) {
  return first([join(home,"Library/Android/sdk"),
    "/opt/homebrew/share/android-commandlinetools","/usr/local/share/android-commandlinetools"]);
}
function macJava() {
  const registered = output("/usr/libexec/java_home");
  return first(["/Applications/Android Studio.app/Contents/jbr/Contents/Home",
    ...(registered ? [registered] : []),
    ...["openjdk@17","openjdk"].map(name=>"/opt/homebrew/opt/"+name+"/libexec/openjdk.jdk/Contents/Home")]);
}

// Return overrides for this process and its children. Respect explicit paths.
export function discover(env = process.env, platform = process.platform, home = homedir()) {
  const found = {};
  const mac = platform === "darwin";
  const validator = env.SPIRV_VAL || Bun.which("spirv-val") ||
    (env.VULKAN_SDK && join(env.VULKAN_SDK,"Bin",binary("spirv-val")));
  if (validator) found.SPIRV_VAL = Bun.which(validator) || resolve(validator);
  const sdk = env.ANDROID_HOME || env.ANDROID_SDK_ROOT ||
    (windows && env.LOCALAPPDATA && join(env.LOCALAPPDATA,"Android","Sdk")) ||
    (mac && macAndroid(home));
  if (sdk) {
    found.ANDROID_HOME = resolve(sdk);
    const ndk = env.ANDROID_NDK_HOME || newest(join(sdk,"ndk"),/^\d+(\.\d+)+$/);
    if (ndk) found.ANDROID_NDK_HOME = resolve(ndk);
  }
  const java = env.JAVA_HOME || (env.ANDROID_STUDIO_HOME && join(env.ANDROID_STUDIO_HOME,"jbr")) ||
    (mac && macJava());
  if (java) found.JAVA_HOME = resolve(java);
  return found;
}

export function doctor(mode, manifests) {
  if (!["desktop","pcvr","quest"].includes(mode)) throw Error("Expected desktop, pcvr or quest");
  Object.assign(process.env,discover());
  const env=process.env;
  const missing=[];
  const check=(label,ok,hint)=>{
    console.log(ok ? "OK  " + label : "FAIL " + label + " — " + hint);
    if (!ok) missing.push(label);
  };
  console.log("Pinned sources", pins(manifests));
  check("Cargo and rustc",Bun.which("cargo") && Bun.which("rustc"),"Install the Rust toolchain with rustup");
  // The macOS simulator bakes for Metal. Only Vulkan bundles need spirv-val.
  const mac = process.platform === "darwin";
  if (!(mac && mode === "desktop")) {
    const validator=env.SPIRV_VAL && output(env.SPIRV_VAL,"--version").split("\n")[0];
    check(validator || "spirv-val",validator?.includes("v2025.1 "),"Set SPIRV_VAL to SPIRV-Tools v2025.1");
  }
  if (mode === "quest") {
    const sdk=env.ANDROID_HOME, ndk=env.ANDROID_NDK_HOME, jdk=env.JAVA_HOME;
    check("Rust Android target",output("rustup","target","list","--installed").includes("aarch64-linux-android"),
      "rustup target add aarch64-linux-android");
    const platform=sdk && androidPlatform(sdk);
    check("Android API 34+",platform && Number(platform.split("-").at(-1))>=34 && file(join(platform,"android.jar")),"Set ANDROID_HOME and install an Android platform");
    const tools=sdk && newest(join(sdk,"build-tools"),/^\d+(\.\d+)+$/);
    check("Android build tools",tools && [binary("aapt"),binary("aapt2"),binary("zipalign"),"lib/d8.jar","lib/apksigner.jar"].every(p=>file(join(tools,p))),"Install SDK Build Tools");
    check("ADB",sdk && file(join(sdk,"platform-tools",binary("adb"))),"Install SDK Platform Tools");
    const host=windows?"windows":process.platform==="darwin"?"darwin":"linux";
    check("NDK arm64",ndk && file(join(ndk,"toolchains/llvm/prebuilt",host+"-x86_64/bin/aarch64-linux-android29-clang"+(windows?".cmd":""))),"Set ANDROID_NDK_HOME or install a side-by-side NDK");
    check("JDK",jdk && ["java","javac","jar"].every(name=>file(join(jdk,"bin",binary(name)))),"Set JAVA_HOME to a full JDK");
    check("Debug signing key",file(join(homedir(),".android/debug.keystore")),"Create your Android debug keystore");
    if (env.EXACT_XR_VALIDATION_LAYER) check("Arm64 validation library",file(env.EXACT_XR_VALIDATION_LAYER),"Check EXACT_XR_VALIDATION_LAYER");
    else console.log("For validation runs also set EXACT_XR_VALIDATION_LAYER.");
  } else if (mac && mode === "desktop") {
    check("Metal compiler",output("xcrun","-f","metal"),"Install Xcode, then run xcodebuild -downloadComponent MetalToolchain");
  } else {
    check("Windows x64",windows && process.arch==="x64",
      mac ? "PC VR needs Windows. macOS has no OpenXR runtime" : "Use x64 Windows for the simulator and PCVR");
    check("Vulkan loader",windows && env.SystemRoot && file(join(env.SystemRoot,"System32/vulkan-1.dll")),"Install a Vulkan graphics driver");
    if (mode==="pcvr") {
      const runtime=output("reg.exe","query","HKLM\\SOFTWARE\\Khronos\\OpenXR\\1","/v","ActiveRuntime","/reg:64")
        .match(/REG_SZ\s+(.+)/)?.[1]?.trim();
      check("Active OpenXR runtime",file(env.XR_RUNTIME_JSON || runtime),"Select the active x64 runtime in the headset software");
    }
  }
  if (missing.length) throw Error("Resolve " + missing.join(", "));
}
