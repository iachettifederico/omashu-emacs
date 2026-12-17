;;; record-file-modes-support.el --- S13 user mode associations -*- lexical-binding: t; -*-
;;
;; The forms below are copied verbatim from ~/.emacs.d/Readme.org §§ Web mode,
;; Yaml, Nix mode, Docker, Ledger mode, and Extra file extensions.  This
;; minimal macro expands only `:mode` because package commands are unavailable
;; under `emacs -Q`; resolution is intentionally against auto-mode-alist.

(defmacro use-package (_name &rest arguments)
  (let ((mode (plist-get arguments :mode)))
    (when mode `(add-to-list 'auto-mode-alist ',mode))))

;; Web mode
(use-package web-mode :ensure t)

;; Yaml
(use-package yaml-ts-mode
  :mode ("\\.ya?ml\\'" . yaml-ts-mode))

;; Nix mode
(use-package nix-ts-mode
  :mode ("\\.nix\\'" . nix-ts-mode))

;; Docker
(use-package dockerfile-ts-mode
  :mode ("Dockerfile\\'" . dockerfile-ts-mode))

;; Ledger mode
(use-package ledger-mode :ensure t)

;; Extra file extensions
(add-to-list 'auto-mode-alist '("Makefile\\..*" . makefile-mode))
(add-to-list 'auto-mode-alist '("\\.js\\'" . js-ts-mode))
(add-to-list 'auto-mode-alist '("\\.jsx\\'" . js-ts-mode))
(add-to-list 'auto-mode-alist '("\\.html\\'" . web-mode))
(add-to-list 'auto-mode-alist '("\\.html\\.erb\\'" . web-mode))
(add-to-list 'auto-mode-alist '("\\.journal\\'" . ledger-mode))
