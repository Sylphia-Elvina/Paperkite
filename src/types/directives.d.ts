import type { vBackdropClose } from "@/directives/backdropClose";

declare module "vue" {
  export interface GlobalDirectives {
    vBackdropClose: typeof vBackdropClose;
  }
}

export {};
