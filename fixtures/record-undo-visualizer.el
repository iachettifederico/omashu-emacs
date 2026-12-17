;;; record-undo-visualizer.el --- Record undo-tree visualizer behavior -*- lexical-binding: t; -*-
;; Usage: EMACS_ORACLE_ELPA=<read-only elpa> HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q -l fixtures/record-undo-visualizer.el fixtures/undo-visualizer.json
;; HOME is isolated because undo-tree creates package state.  The ELPA directory is
;; read-only and supplied by the environment so the fixture contains no user paths.

(require 'json)
(let ((elpa (or (getenv "EMACS_ORACLE_ELPA")
                (error "set EMACS_ORACLE_ELPA to the read-only undo-tree elpa directory"))))
  ;; undo-tree depends on queue and diff from the same read-only ELPA tree.
  (dolist (entry (directory-files elpa t "\\`[^.]"))
    (when (file-directory-p entry) (add-to-list 'load-path entry))))
(require 'undo-tree)
(global-undo-tree-mode 1)

(defun record-undo-visualizer--text (buffer)
  (with-current-buffer buffer
    (buffer-substring-no-properties (point-min) (point-max))))

(defun record-undo-visualizer--window (window)
  (list (cons 'buffer (buffer-name (window-buffer window)))
        (cons 'edges (append (window-edges window) nil))
        (cons 'selected (eq (selected-window) window))
        (cons 'point (with-current-buffer (window-buffer window) (point)))))

(defun record-undo-visualizer--snapshot (label source)
  (let ((tree (get-buffer " *undo-tree*")))
    (list (cons 'label label)
          (cons 'tree (and tree (record-undo-visualizer--text tree)))
          (cons 'tree_point (and tree (with-current-buffer tree (point))))
          (cons 'source (record-undo-visualizer--text source))
          (cons 'source_point (with-current-buffer source (point)))
          (cons 'windows (mapcar #'record-undo-visualizer--window (window-list nil 'no-minibuf))))))

(defun record-undo-visualizer--insert (character)
  (undo-auto-amalgamate)
  (let ((this-command 'self-insert-command)) (self-insert-command 1 character))
  (undo-boundary)
  (setq last-command 'self-insert-command))

(defun record-undo-visualizer--call (command)
  ;; The visualizer's commands use window selection, so invoke the key's bound
  ;; command from its selected visualizer window exactly as the command loop would.
  (call-interactively command))

(let ((json-encoding-pretty-print t)
      (output (or (car command-line-args-left) "fixtures/undo-visualizer.json"))
      (cases nil))
  (with-temp-buffer
    (rename-buffer "visualizer-source")
    (buffer-enable-undo)
    (undo-tree-mode 1)
    (record-undo-visualizer--insert ?a)
    (undo-tree-undo)
    (record-undo-visualizer--insert ?b)
    (undo-tree-visualize)
    (let ((source (get-buffer "visualizer-source")) (snapshots nil))
      (push (record-undo-visualizer--snapshot "open" source) snapshots)
      (record-undo-visualizer--call 'undo-tree-visualize-undo)
      (push (record-undo-visualizer--snapshot "p" source) snapshots)
      (record-undo-visualizer--call 'undo-tree-visualize-switch-branch-left)
      (push (record-undo-visualizer--snapshot "b" source) snapshots)
      (record-undo-visualizer--call 'undo-tree-visualize-redo)
      (push (record-undo-visualizer--snapshot "n" source) snapshots)
      (record-undo-visualizer--call 'undo-tree-visualize-undo)
      (record-undo-visualizer--call 'undo-tree-visualize-switch-branch-right)
      (push (record-undo-visualizer--snapshot "f" source) snapshots)
      (record-undo-visualizer--call 'undo-tree-visualize-redo)
      (push (record-undo-visualizer--snapshot "redo-branch" source) snapshots)
      (record-undo-visualizer--call 'undo-tree-visualizer-quit)
      (push `((name . "quit keeps selected state")
              (snapshots . ,(nreverse snapshots))
              (after_quit . ,(record-undo-visualizer--text source))
              (after_quit_point . ,(with-current-buffer source (point)))
              (tree_alive . ,(and (get-buffer " *undo-tree*") t))) cases)
      (switch-to-buffer source)
      (undo-tree-visualize)
      (let ((abort-snapshots nil))
        (record-undo-visualizer--call 'undo-tree-visualize-undo)
        (push (record-undo-visualizer--snapshot "p" source) abort-snapshots)
        (record-undo-visualizer--call 'undo-tree-visualizer-abort)
        (push `((name . "abort restores opening state")
                (snapshots . ,(nreverse abort-snapshots))
                (after_abort . ,(record-undo-visualizer--text source))
                (after_abort_point . ,(with-current-buffer source (point)))
                (tree_alive . ,(and (get-buffer " *undo-tree*") t))) cases))))
  (with-temp-file output
    (insert (json-encode (vconcat (nreverse cases))) "\n")))
