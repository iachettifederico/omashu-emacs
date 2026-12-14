;;; record-theme.el --- Record the user's theme faces as the color oracle -*- lexical-binding: t; -*-

;; Usage (from the repository root):
;;   script -qec "TERM=xterm-direct COLORTERM=truecolor emacs -nw -Q -l fixtures/record-theme.el" /dev/null
;; It must run in a 24-bit color terminal frame: batch Emacs has no color display, so
;; the theme's display-conditional face specs would not apply (most colors come out nil).
;; Writes fixtures/theme.json: for each face, the resolved foreground, background,
;; weight and slant (inheritance followed), as the user's Emacs shows them with
;; doom-ir-black and bold/italic enabled (~/.emacs.d/Readme.org, § Appearance / Theme).

(require 'json)
(require 'package)

(setq package-user-dir (expand-file-name "~/.emacs.d/elpa"))
(package-initialize)
(require 'doom-themes)
;; ivy's faces only exist once ivy is loaded; the user's minibuffer is ivy-style
;; (odd/tasks/minibuffer-m2.md), so record the theme's ivy faces too.
(let ((package-user-dir (expand-file-name ".cache/ivy-elpa")))
  (package-initialize))
(require 'ivy)
;; hl-line's face only exists once the library is loaded (the user enables global-hl-line-mode).
(require 'hl-line)
;; markdown-mode and web-mode open .md and .html.erb files in the user's Emacs (milestone 8);
;; their faces only exist once the libraries are loaded.
(require 'markdown-mode)
(require 'web-mode)
;; Magit is deliberately loaded from the repository cache, not the user's ELPA
;; tree, so these are the faces used by the recorded M11 oracle.
(let ((magit-cache (expand-file-name ".cache/magit-elpa" default-directory)))
  (dolist (package '("magit-20261024.1444" "magit-section-20261024.1048"
                     "with-editor-20260101.1848" "llama-20261001.1538"
                     "cond-let-20261001.1537" "dash-20250312.1307"))
    (add-to-list 'load-path (expand-file-name package magit-cache))))
(require 'magit)
(setq doom-themes-enable-bold t
      doom-themes-enable-italic t)
(load-theme 'doom-ir-black t)

;; The user's Dired setup loads diredfl and applies these overrides afterwards.
;; Keep this order: diredfl defines the faces, then the configuration selects its
;; final foreground/slant attributes.
(require 'diredfl)
(set-face-attribute 'diredfl-dir-name nil :foreground "#66d9ef" :weight 'normal)
(set-face-attribute 'diredfl-file-name nil :foreground "#f8f8f2")
(set-face-attribute 'diredfl-symlink nil :foreground "#fd971f" :slant 'italic)
(set-face-attribute 'diredfl-exec-priv nil :foreground "#a6e22e")
(set-face-attribute 'diredfl-read-priv nil :foreground "#f92672")
(set-face-attribute 'diredfl-write-priv nil :foreground "#fd971f")

(defconst record-theme-faces
  '(default cursor region highlight hl-line mode-line mode-line-inactive vertical-border
    minibuffer-prompt error warning success line-number line-number-current-line
    font-lock-keyword-face font-lock-string-face font-lock-doc-face
    font-lock-comment-face font-lock-comment-delimiter-face
    font-lock-function-name-face font-lock-function-call-face
    font-lock-variable-name-face font-lock-variable-use-face
    font-lock-type-face font-lock-constant-face font-lock-builtin-face
    font-lock-preprocessor-face font-lock-number-face font-lock-operator-face
    font-lock-property-name-face font-lock-property-use-face
    font-lock-punctuation-face font-lock-bracket-face font-lock-delimiter-face
    font-lock-escape-face font-lock-regexp-grouping-backslash
    font-lock-regexp-grouping-construct font-lock-negation-char-face
    font-lock-warning-face font-lock-misc-punctuation-face
    ivy-current-match ivy-minibuffer-match-face-1 ivy-minibuffer-match-face-2
    ivy-minibuffer-match-face-3 ivy-minibuffer-match-face-4 ivy-confirm-face
    diredfl-dir-name diredfl-file-name diredfl-symlink diredfl-exec-priv
    diredfl-read-priv diredfl-write-priv diredfl-dir-heading
    diredfl-ignored-file-name diredfl-flag-mark diredfl-deletion
    diredfl-dir-priv diredfl-no-priv diredfl-number diredfl-date-time
    markdown-header-face markdown-header-face-1 markdown-header-face-2 markdown-header-face-3
    markdown-header-face-4 markdown-header-face-5 markdown-header-face-6
    markdown-header-delimiter-face markdown-header-rule-face markdown-markup-face
    markdown-list-face markdown-blockquote-face markdown-code-face markdown-inline-code-face
    markdown-pre-face markdown-url-face markdown-plain-url-face markdown-link-face
    markdown-reference-face markdown-link-title-face markdown-italic-face markdown-bold-face
    markdown-language-keyword-face web-mode-block-delimiter-face
    magit-section-heading magit-section-highlight magit-branch-local magit-branch-remote
    magit-hash magit-filename magit-diff-context magit-diff-context-highlight
    magit-diff-added magit-diff-added-highlight magit-diff-removed
    magit-diff-removed-highlight magit-diff-file-heading
    magit-diff-file-heading-selection magit-diff-hunk-heading
    magit-diff-hunk-heading-highlight magit-diff-lines-heading
    magit-diffstat-added magit-diffstat-removed)
  "Faces the editor maps tree-sitter captures and UI elements to.")

(defun record-theme--value (face attribute)
  (let ((value (face-attribute face attribute nil t)))
    (if (or (eq value 'unspecified) (null value)) nil (format "%s" value))))

;; Doom themes choose different colors on 256-color displays; only record true color.
(unless (>= (display-color-cells) 16777216)
  (error "record-theme: need a 24-bit color frame, got %s colors" (display-color-cells)))

(let ((json-encoding-pretty-print t)
      (faces nil))
  (dolist (face record-theme-faces)
    (when (facep face)
      (push (cons face
                  `((foreground . ,(record-theme--value face :foreground))
                    (background . ,(record-theme--value face :background))
                    (weight . ,(record-theme--value face :weight))
                    (slant . ,(record-theme--value face :slant))))
            faces)))
  (with-temp-file "fixtures/theme.json"
    (insert (json-encode `((theme . "doom-ir-black")
                           (emacs . ,emacs-version)
                           (display_colors . ,(display-color-cells))
                           (faces . ,(nreverse faces))))
            "\n"))
  (message "record-theme: wrote %d faces" (length record-theme-faces)))

(unless noninteractive
  (kill-emacs 0))

;;; record-theme.el ends here
