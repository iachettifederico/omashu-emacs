;;; C-M is the terminal surrogate for the editor's C-M-s -> H translation.
((:name "C-M click adds and removes a fake cursor"
  :before "alpha beta\n"
  :setup ((add-to-list 'load-path (expand-file-name ".cache/mc-elpa/multiple-cursors-20260117.1733" default-directory))
          (require 'mc-mark-more)
          (global-set-key (kbd "C-M-<down-mouse-1>") #'ignore)
          (global-set-key (kbd "C-M-<mouse-1>") #'mc/add-cursor-on-click))
  :actions ((:events ((0.0 "\e[<24;8;1M\e[<24;8;1m")) :snapshot "after-add")
            (:events ((0.0 "\e[<24;8;1M\e[<24;8;1m")) :snapshot "after-remove"))))
