export default {
  package:"vr-workshop", bin:"vr-workshop", library:"vr_workshop",
  title:"Workshop", id:"dev.exact3vr.workshop", probe:"workshop",
  shader:{fromSdk:true,package:"exact-game-quest-vulkan",example:"vk_bake",bundle:"workshop.vk"},
  scenarios:[{name:"scene",script:"examples/workshop/play.xr"}],
  qualification:{
    complete:"Workshop closed",
    report(log) {
      if (!log.includes("WORKSHOP_OK pairs=270 actions=3 audio=nonzero") ||
          !log.includes("Vulkan live validation complete") ||
          !log.includes("Vulkan stereo projection submitted") ||
          /failed|panicked|VUID-|controllers: (vibration:|expected one xr pulse)/.test(log))
        throw Error("Incomplete workshop check");
      return {actions:3,focused:270,validation:true,audio:"nonzero"};
    },
  },
};
