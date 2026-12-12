;;; Ivy mouse recordings use xterm SGR bytes at 1-based terminal cells.
;;; The first action opens the minibuffer through the real command loop; later bytes
;;; therefore exercise Ivy's actual mouse bindings while it is active.
((:name "ivy find-file click first candidate"
  :before ""
  :setup ((require 'package) (setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)) (package-initialize) (require 'ivy) (ivy-mode 1) (setq default-directory (expand-file-name ".cache/ivy-files/" default-directory)))
  :capture-minibuffer t :capture-target t :normalize record-mouse--normalize-ivy
  :actions ((:events ((0.0 "\C-x\C-f")) :snapshot "opened")
            (:events ((0.1 "\e[<0;8;16M") (0.1 "\e[<0;8;16m")) :snapshot "clicked")))
 (:name "ivy find-file click different candidate"
  :before ""
  :setup ((require 'package) (setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)) (package-initialize) (require 'ivy) (ivy-mode 1) (setq default-directory (expand-file-name ".cache/ivy-files/" default-directory)))
  :capture-minibuffer t :capture-target t :normalize record-mouse--normalize-ivy
  :actions ((:events ((0.0 "\C-x\C-f")) :snapshot "opened")
            (:events ((0.1 "\e[<0;8;18M") (0.1 "\e[<0;8;18m")) :snapshot "clicked")))
 (:name "ivy find-file wheel over candidate list"
  :before ""
  :setup ((require 'package) (setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)) (package-initialize) (require 'ivy) (ivy-mode 1) (setq default-directory (expand-file-name ".cache/ivy-files/" default-directory)))
  :capture-minibuffer t :capture-target t :normalize record-mouse--normalize-ivy
  :actions ((:events ((0.0 "\C-x\C-f")) :snapshot "opened")
            (:events ((0.1 "\e[<65;8;17M")) :snapshot "wheeled")))
 (:name "ivy find-file click outside minibuffer"
  :before ""
  :setup ((require 'package) (setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)) (package-initialize) (require 'ivy) (ivy-mode 1) (setq default-directory (expand-file-name ".cache/ivy-files/" default-directory)))
  :capture-minibuffer t :capture-target t :normalize record-mouse--normalize-ivy
  :actions ((:events ((0.0 "\C-x\C-f")) :snapshot "opened")
            (:events ((0.1 "\e[<0;8;5M") (0.1 "\e[<0;8;5m")) :snapshot "outside")))
 (:name "ivy switch-to-buffer click first candidate"
  :before ""
  :setup ((require 'package) (setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)) (package-initialize) (require 'ivy) (ivy-mode 1) (get-buffer-create "mouse-buffer-one") (get-buffer-create "mouse-buffer-two"))
  :capture-minibuffer t :capture-target t :normalize record-mouse--normalize-ivy
  :actions ((:events ((0.0 "\C-xb")) :snapshot "opened")
            (:events ((0.1 "\e[<0;8;19M") (0.1 "\e[<0;8;19m")) :snapshot "clicked")))
 (:name "ivy switch-to-buffer click different candidate"
  :before ""
  :setup ((require 'package) (setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)) (package-initialize) (require 'ivy) (ivy-mode 1) (get-buffer-create "mouse-buffer-one") (get-buffer-create "mouse-buffer-two") (switch-to-buffer "mouse-buffer-two"))
  :capture-minibuffer t :capture-target t :normalize record-mouse--normalize-ivy
  :actions ((:events ((0.0 "\C-xb")) :snapshot "opened")
            (:events ((0.1 "\e[<0;8;20M") (0.1 "\e[<0;8;20m")) :snapshot "clicked")))
 (:name "ivy switch-to-buffer wheel over candidate list"
  :before ""
  :setup ((require 'package) (setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)) (package-initialize) (require 'ivy) (ivy-mode 1) (get-buffer-create "mouse-buffer-one") (get-buffer-create "mouse-buffer-two"))
  :capture-minibuffer t :capture-target t :normalize record-mouse--normalize-ivy
  :actions ((:events ((0.0 "\C-xb")) :snapshot "opened")
            (:events ((0.1 "\e[<65;8;20M")) :snapshot "wheeled")))
 (:name "ivy switch-to-buffer click outside minibuffer"
  :before ""
  :setup ((require 'package) (setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)) (package-initialize) (require 'ivy) (ivy-mode 1) (get-buffer-create "mouse-buffer-one") (get-buffer-create "mouse-buffer-two"))
  :capture-minibuffer t :capture-target t :normalize record-mouse--normalize-ivy
  :actions ((:events ((0.0 "\C-xb")) :snapshot "opened")
            (:events ((0.1 "\e[<0;8;5M") (0.1 "\e[<0;8;5m")) :snapshot "outside"))))
