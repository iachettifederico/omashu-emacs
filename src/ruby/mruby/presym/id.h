/*
 * Nix's mruby-4.0 development package omits its generated presymbol table.
 * The shim uses these names only, so fall back to normal runtime interning.
 */
#ifndef OMASHU_EMACS_MRUBY_PRESYM_ID_H
#define OMASHU_EMACS_MRUBY_PRESYM_ID_H
#define MRB_SYM_Editor mrb_intern_lit(mrb, "Editor")
#define MRB_SYM___host mrb_intern_lit(mrb, "__host")
#define MRB_SYM___run mrb_intern_lit(mrb, "__run")
#define MRB_SYM_message mrb_intern_lit(mrb, "message")
#endif
