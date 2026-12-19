((:name "yas choose value with Vertico and Orderless"
  :capture-vertico t
  :setup ((require 'package)
          (setq package-user-dir (getenv "EMACS_ORACLE_ELPA"))
          (package-initialize)
          (require 'vertico)
          (require 'orderless)
          (require 'vertico-sort)
          (vertico-mode 1)
          (setq completion-styles '(orderless basic)
                completion-category-defaults nil
                completion-category-overrides '((file (styles partial-completion)))
                orderless-matching-styles '(orderless-literal orderless-initialism))
          (require 'yasnippet)
          (yas-minor-mode 1)
          (yas-define-snippets 'fundamental-mode
            '(("shebang" "#!${1:`(yas-choose-value '(\"/usr/bin/env ruby\" \"/bin/bash\" \"/bin/sh\"))`}\n$0" "Shebang Line"))))
  :start (progn (fundamental-mode) (yas-minor-mode 1) (insert "shebang") (yas-expand))
  :actions ((:snapshot "empty") (:keys "C-n RET" :snapshot "accepted"))))
