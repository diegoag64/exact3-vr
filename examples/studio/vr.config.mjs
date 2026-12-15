export default {
  package:"vr-studio", bin:"vr-studio", library:"vr_studio",
  title:"Studio", id:"dev.exact3vr.studio", probe:"studio",
  shader:{fromSdk:true,package:"exact-vr-native",example:"bake_native",bundle:"studio.vk"},
  scenarios:[{name:"scene",script:"examples/studio/play.xr"}],
  qualification:{
    desktop:true, timedPairs:270,
    complete:"Studio closed",
    report(log) {
      if (!log.includes("STUDIO_OK pairs=270 actions=3 audio=nonzero") ||
          !log.includes("Vulkan live validation complete") ||
          !log.includes("Vulkan stereo projection submitted") ||
          /failed|panicked|VUID-|controllers: (vibration:|expected one xr pulse)/.test(log))
        throw Error("Incomplete studio check");
      const timing=log.match(/build_p95_us=(\d+)/);
      if (!timing) throw Error("Missing Studio timing");
      return {actions:3,focused:270,validation:true,audio:"nonzero",buildP95Us:+timing[1]};
    },
  },
};
