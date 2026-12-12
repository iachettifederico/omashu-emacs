((:name "fundamental word through buffer"
  :before "alpha be▮ta gamma"
  :mode fundamental-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil)
          (global-set-key (kbd "<f5>") #'er/expand-region)
          (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "fundamental double quoted string"
  :before "say \"he▮llo world\" now"
  :mode fundamental-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>"))
 (:name "fundamental nested delimiters"
  :before "one (two [th▮ree] four) five"
  :mode fundamental-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "text sentence and paragraph"
  :before "First sentence. Second sen▮tence!\n\nThird paragraph."
  :mode text-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "text active external region"
  :before "alpha ◆beta gam▮ma delta"
  :mode text-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f6>" "<f6>"))
 (:name "text buffer boundaries and extra expansion"
  :before "▮edge"
  :mode text-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby symbol call chain"
  :before "result = foo.ba▮r(baz)"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby double quoted string"
  :before "puts \"hel▮lo #{name}\""
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby single quoted string and comment"
  :before "value = 'hel▮lo' # trailing comment"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby nested delimiters"
  :before "items = [one, {two: (thr▮ee)}]"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby do end block"
  :before "items.each do |item|\n  puts it▮em\nend"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby def and class blocks"
  :before "class Thing\n  def call\n    wor▮k\n  end\nend"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "json property string nested braces"
  :before "{\"key\": [\"val▮ue\", {\"n\": 1}]}"
  :mode js-json-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "javascript call chain comment and braces"
  :before "// comment\nconst value = foo.ba▮r({baz: 1});"
  :mode js-json-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "javascript active external region"
  :before "const ◆foo.ba▮r(baz);"
  :mode js-json-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f6>" "<f6>"))
 (:name "fundamental non-expand command resets history"
  :before "alpha be▮ta gamma"
  :mode fundamental-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil)
          (global-set-key (kbd "<f5>") #'er/expand-region)
          (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "C-a" "<f5>" "<f6>"))
 (:name "fundamental non-ASCII words"
  :before "café ñan▮dú"
  :mode fundamental-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f6>" "<f6>"))
 (:name "fundamental non-ASCII string"
  :before "say \"caf▮é au lait\""
  :mode fundamental-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>"))
 (:name "text non-ASCII paragraph"
  :before "Café dé▮jà vu. Ñandú walks.\n\nRésumé bientôt."
  :mode text-mode
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby non-ASCII words and string"
  :before "café = \"olé ñan▮dú\""
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby do block after call"
  :before "items.each do |x|\n  puts ▮x\nend"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby if block"
  :before "if cond\n  ▮a\nend"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby nested module blocks"
  :before "module M\n  class C\n    def m\n      ▮x\n    end\n  end\nend"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby brace block"
  :before "items.each { |x| ▮x }"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "json nested non-ASCII value"
  :before "{\"outer\": {\"value\": \"caf▮é\"}}"
  :mode js-json-mode
  :diverge "user L7: granular syntax-tree expansion"
  :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f5>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>" "<f6>"))
 (:name "ruby string if does not open a block"
  :before "def run\n  puts \"if\"\n  tar▮get\nend\n"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion" :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>"))
 (:name "ruby modifier if does not open a block"
  :before "def run\n  work if ready\n  tar▮get\nend\n"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion" :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>"))
 (:name "ruby dotted class call does not open a block"
  :before "def run\n  object.class\n  tar▮get\nend\n"
  :mode ruby-mode
  :diverge "user L7: granular syntax-tree expansion" :requires (expand-region)
  :setup ((setq expand-region-fast-keys-enabled nil) (global-set-key (kbd "<f5>") #'er/expand-region) (global-set-key (kbd "<f6>") #'er/contract-region))
  :actions ("<f5>" "<f5>" "<f5>")))
