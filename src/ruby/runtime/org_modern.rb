# The user's `(org-mode . org-modern-mode)` hook, expressed through the native
# buffer-local minor-mode toggle so only the current Org buffer is affected.
module Editor
  command(:"org-modern-mode") { __host("org_modern_mode") }
  add_hook(:org_mode) { __host("org_modern_mode") }
end
