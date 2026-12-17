;;; which-key-pages.cases.el --- Interactive oracle cases for M13 S10 -*- lexical-binding: t; -*-

((:name "C-x pages at 80 columns"
  :no-ivy t :recursive-edit t
  :setup ((require 'which-key)
          (setq which-key-idle-delay 0.4 which-key-max-description-length 60
                which-key-max-display-columns nil which-key-allow-imprecise-window-fit t
                which-key-sort-order 'which-key-key-order-alpha)
          (defun which-key-pages--snapshot ()
            `((width . ,(frame-width)) (header . ,(current-message))
              (which_key . ,(with-current-buffer " *which-key*" (buffer-substring-no-properties (point-min) (point-max))))))
          (which-key-mode 1))
  :snapshot-data which-key-pages--snapshot :start (recursive-edit)
  :actions ((:keys "C-x" :wait 0.5 :snapshot "page-1")
            (:keys "C-h n" :wait 0.1 :snapshot "page-2")
            (:keys "C-h n" :wait 0.1 :snapshot "page-3")
            (:keys "C-h p" :wait 0.1 :snapshot "page-2-again")
            (:keys "C-]")))
 (:name "C-c page at 80 columns"
  :no-ivy t :recursive-edit t
  :setup ((require 'which-key)
          (setq which-key-idle-delay 0.4 which-key-max-description-length 60
                which-key-max-display-columns nil which-key-allow-imprecise-window-fit t
                which-key-sort-order 'which-key-key-order-alpha)
          (defun which-key-pages--snapshot ()
            `((width . ,(frame-width)) (header . ,(current-message))
              (which_key . ,(with-current-buffer " *which-key*" (buffer-substring-no-properties (point-min) (point-max))))))
          (which-key-mode 1))
  :snapshot-data which-key-pages--snapshot :start (recursive-edit)
  :actions ((:keys "C-c" :wait 0.5 :snapshot "page") (:keys "C-]"))))
