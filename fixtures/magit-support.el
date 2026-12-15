;;; magit-support.el --- Deterministic Magit recording repositories -*- lexical-binding: t; -*-

(require 'cl-lib)

(defconst magit-record-source-root
  (file-name-directory
   (directory-file-name
    (file-name-directory (or load-file-name buffer-file-name default-directory)))))
(defconst magit-record-root (expand-file-name ".cache/magit-repos" default-directory))
(defconst magit-record-home (expand-file-name "home" magit-record-root))
(defvar capture-interactive--root)
(defvar magit-record-package-dir nil)
(defvar magit-record-repo nil)
(defvar magit-record-captured-git-log nil)
(defvar magit-record-setup-commands nil)
(defvar magit-record-capturing-setup nil)
(defvar magit-record-data-category nil)
(defvar magit-record-write-directory nil)

(defun magit-record--environment ()
  "Return the isolated environment shared by every recorded builder command."
  `(("GIT_CONFIG_GLOBAL" . "/dev/null")
    ("GIT_CONFIG_NOSYSTEM" . "1")
    ("HOME" . ,magit-record-home)
    ("GIT_AUTHOR_NAME" . "Magit Recorder")
    ("GIT_AUTHOR_EMAIL" . "magit@example.test")
    ("GIT_COMMITTER_NAME" . "Magit Recorder")
    ("GIT_COMMITTER_EMAIL" . "magit@example.test")
    ("GIT_AUTHOR_DATE" . "2026-01-02T03:04:05+0000")
    ("GIT_COMMITTER_DATE" . "2026-01-02T03:04:05+0000")
    ("GIT_CONFIG_COUNT" . "3")
    ("GIT_CONFIG_KEY_0" . "init.defaultBranch")
    ("GIT_CONFIG_VALUE_0" . "main")
    ("GIT_CONFIG_KEY_1" . "commit.gpgSign")
    ("GIT_CONFIG_VALUE_1" . "false")
    ("GIT_CONFIG_KEY_2" . "core.hooksPath")
    ("GIT_CONFIG_VALUE_2" . "/dev/null")))

(defun magit-record--install-environment ()
  "Make all Magit subprocesses inherit the deterministic builder environment."
  ;; devenv exports GIT_EDITOR=true and GIT_SEQUENCE_EDITOR=true.  Those make
  ;; Git silently skip Magit's with-editor buffers, unlike the user's GUI
  ;; shell.  Clear editor/pager overrides so Magit supplies its own handlers.
  (dolist (variable '("GIT_EDITOR" "GIT_SEQUENCE_EDITOR" "GIT_PAGER"))
    (setenv variable nil))
  (dolist (entry (magit-record--environment))
    (setenv (car entry) (cdr entry))))

(defun magit-record--directory-name (directory)
  "Return DIRECTORY's stable replay location relative to the recording root."
  (file-relative-name directory magit-record-root))

(defun magit-record--call (directory &rest args)
  "Run git ARGS in DIRECTORY with no user or system configuration and record it."
  (let* ((environment (magit-record--environment))
         (process-environment
          (append (mapcar (lambda (entry) (concat (car entry) "=" (cdr entry))) environment)
                  process-environment)))
    (when magit-record-capturing-setup
      (push `((kind . "git")
              (directory . ,(magit-record--directory-name directory))
              (args . ,(vconcat args))
              (env . ,environment))
            magit-record-setup-commands))
    (with-temp-buffer
      (let ((status (apply #'process-file "git" nil t nil "-C" directory args)))
        (unless (zerop status) (error "git %s: %s" (string-join args " ") (buffer-string)))
        (buffer-string)))))

(defun magit-record-write (name contents)
  (let ((path (expand-file-name name magit-record-repo)))
    (when magit-record-capturing-setup
      (push (append `((kind . "write") (path . ,name) (contents . ,contents))
                    (when magit-record-write-directory
                      `((directory . ,(magit-record--directory-name magit-record-repo)))))
            magit-record-setup-commands))
    (make-directory (file-name-directory path) t)
    (with-temp-file path (insert contents))
    path))

(defun magit-record-commit (message)
  (magit-record--call magit-record-repo "add" "-A")
  (magit-record--call magit-record-repo "commit" "-m" message))

(defun magit-record-make-repo (case &optional remote)
  "Build CASE's fresh repository and optionally a bare origin beside it."
  (setq magit-record-repo (expand-file-name case magit-record-root))
  (make-directory magit-record-home t)
  ;; Each interactive recorder invocation has a fresh run directory.
  (make-directory magit-record-repo t)
  (magit-record--call magit-record-repo "init")
  (magit-record-write "tracked.txt" "base\n")
  (magit-record-write "café-λ.txt" "olá λ\n")
  (magit-record-commit "initial")
  (when remote
    (let ((origin (expand-file-name (concat case "-origin.git") magit-record-root)))
      (magit-record--call magit-record-root "init" "--bare" origin)
      (magit-record--call magit-record-repo "remote" "add" "origin" origin)
      (magit-record--call magit-record-repo "push" "-u" "origin" "main")))
  magit-record-repo)

(defun magit-record-populate-status ()
  "Add every status category S1 displays, including an unpushed commit."
  ;; First commit is ahead of origin; subsequent changes remain in status.
  (magit-record-write "unpushed.txt" "unpushed\n")
  (magit-record-commit "unpushed commit")
  (magit-record-write "stash.txt" "stash me\n")
  (magit-record--call magit-record-repo "add" "stash.txt")
  (magit-record--call magit-record-repo "stash" "push" "-m" "recorded stash")
  (magit-record-write "tracked.txt" "base\nunstaged line\n")
  (magit-record-write "staged.txt" "staged line\n")
  (magit-record--call magit-record-repo "add" "staged.txt")
  (magit-record-write "untracked-ß.txt" "untracked café\n"))

(defun magit-record-prepare-log (case)
  "Build CASE with a stable multi-commit history and an unstaged change for S3."
  (setq magit-record-captured-git-log nil
        magit-record-setup-commands nil
        magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record-configure)
        (magit-record-make-repo case)
        ;; Keep the commits fixed through magit-record--environment.  The third
        ;; commit deliberately changes two files so revision buffers show both.
        (magit-record-write "log.txt" "log history\n")
        (magit-record-commit "add log history")
        (magit-record-write "tracked.txt" "base\ncommit detail\n")
        (magit-record-write "café-λ.txt" "olá λ\ncommit detail\n")
        (magit-record-commit "change two files")
        ;; `main' is the branch ref displayed beside HEAD; retain one worktree
        ;; change for d d's unstaged diff.
        (magit-record-write "tracked.txt" "base\ncommit detail\nunstaged line\n"))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-prepare-graph-log (case)
  "Build CASE with a merge, tag, local branch, and remote-tracking ref for S3."
  (setq magit-record-captured-git-log nil
        magit-record-setup-commands nil
        magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record-configure)
        (magit-record-make-repo case t)
        ;; Keep v1.0 on the oldest commit so the graph has a non-HEAD tag.
        (magit-record--call magit-record-repo "tag" "v1.0")
        (magit-record--call magit-record-repo "checkout" "-b" "feature")
        (magit-record-write "feature.txt" "feature one\n")
        (magit-record-commit "feature one")
        (magit-record-write "feature.txt" "feature one\nfeature two\n")
        (magit-record-commit "feature two")
        (magit-record--call magit-record-repo "checkout" "main")
        (magit-record-write "main.txt" "main work\n")
        (magit-record-commit "main work")
        (magit-record--call magit-record-repo "merge" "--no-ff" "feature" "-m" "merge feature")
        (magit-record--call magit-record-repo "push" "origin" "main"))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-normalize (value)
  "Replace throwaway repository paths in recorder output."
  (when value
    (let ((text (format "%s" value)))
      ;; Normalize the repository root first to preserve existing setup-command
      ;; paths as <MAGIT-REPOS>/home.
      (setq text (replace-regexp-in-string (regexp-quote magit-record-root) "<MAGIT-REPOS>" text t t))
      (setq text (replace-regexp-in-string (regexp-quote magit-record-home) "<MAGIT-HOME>" text t t))
      (setq text (replace-regexp-in-string (regexp-quote (abbreviate-file-name magit-record-root)) "<MAGIT-REPOS>" text t t))
      ;; Recorder load messages can mention machine-specific source and scratch paths.
      (setq text (replace-regexp-in-string (concat "/" "home/[^[:space:]’]+") "<HOME>" text))
      (setq text (replace-regexp-in-string "/tmp/[^[:space:]’]+" "<TMP>" text))
      text)))

;; Mechanical translation of Log L2's use-package form: use-package is absent under -Q.
;; Values and ordering are exactly its :bind, :custom, then :config clauses.
(defun magit-record-configure ()
  (magit-record--install-environment)
  (require 'hi-lock) ; Magit reads this minor-mode variable while initializing status.
  (require 'server)
  (setq server-socket-dir (expand-file-name "server" magit-record-root)
        server-name "magit-record")
  (make-directory server-socket-dir t)
  (set-file-modes server-socket-dir #o700)
  (server-start)
  ;; The shared recorder exposes Ivy's package cache in each isolated run;
  ;; Magit itself remains loaded directly from the source checkout's cache.
  (setq magit-record-package-dir
        (expand-file-name ".cache/magit-elpa" magit-record-source-root))
  (add-to-list 'load-path (expand-file-name "magit-20261024.1444" magit-record-package-dir))
  (add-to-list 'load-path (expand-file-name "magit-section-20261024.1048" magit-record-package-dir))
  (add-to-list 'load-path (expand-file-name "with-editor-20260101.1848" magit-record-package-dir))
  (add-to-list 'load-path (expand-file-name "llama-20261001.1538" magit-record-package-dir))
  (add-to-list 'load-path (expand-file-name "cond-let-20261001.1537" magit-record-package-dir))
  (add-to-list 'load-path (expand-file-name "dash-20250312.1307" magit-record-package-dir))
  (require 'magit)
  (setq with-editor-emacsclient-executable (or (executable-find "emacsclient")
                                               (error "matching emacsclient unavailable")))
  (global-set-key (kbd "C-c g") #'magit-status)
  (global-set-key (kbd "C-c C-g") #'magit-status)
  ;; M11 S9: requested global bindings, layered on the user's configuration.
  (global-set-key (kbd "C-<") #'beginning-of-buffer)
  (global-set-key (kbd "C->") #'end-of-buffer)
  (setq magit-display-buffer-function #'magit-display-buffer-fullframe-status-v1
        magit-bury-buffer-function #'fiachetti/magit-quit-session
        git-commit-fill-column 1000
        git-commit-finish-query-functions nil
        git-commit-summary-max-length 1000)
  (advice-add 'magit-status :after #'fiachetti/magit-status-show-level-2))

;; The following definitions are copied verbatim from odd/tasks/magit-m11.md L2.
(defun fiachetti/magit-status-show-level-2 (&rest _)
  "Expand all magit status sections to level 2."
  (when (derived-mode-p 'magit-status-mode)
    (magit-section-show-level-2-all)))
(defun fiachetti/magit-quit-session (&optional kill-buffer)
  "Restore the previous window configuration, killing status buffers.
Other magit buffers are only buried unless KILL-BUFFER is non-nil."
  (magit-restore-window-configuration
   (or kill-buffer (derived-mode-p 'magit-status-mode))))

(defun magit-record-prepare (case &optional remote)
  (setq magit-record-captured-git-log nil
        magit-record-setup-commands nil
        magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record-configure)
        (magit-record-make-repo case remote)
        (magit-record-populate-status))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-prepare-branch (case)
  "Build CASE with main and feature branches plus staged and unstaged changes."
  (setq magit-record-captured-git-log nil
        magit-record-setup-commands nil
        magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record-configure)
        (magit-record-make-repo case)
        (magit-record--call magit-record-repo "checkout" "-b" "feature")
        (magit-record-write "feature.txt" "feature\n")
        (magit-record-commit "feature commit")
        (magit-record--call magit-record-repo "checkout" "main")
        (magit-record-write "tracked.txt" "base\nunstaged line\n")
        (magit-record-write "staged.txt" "staged line\n")
        (magit-record--call magit-record-repo "add" "staged.txt"))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-prepare-spin (case &optional unpushed)
  "Build CASE on main tracking origin/main, optionally with two commits ahead."
  (setq magit-record-captured-git-log nil
        magit-record-setup-commands nil
        magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record-configure)
        (magit-record-make-repo case t)
        (when unpushed
          (magit-record-write "spin.txt" "first unpushed commit\n")
          (magit-record-commit "first unpushed commit")
          (magit-record-write "spin.txt" "first unpushed commit\nsecond unpushed commit\n")
          (magit-record-commit "second unpushed commit")))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-spin-snapshot-data ()
  "Return branch identity and decorated refs alongside normal Magit snapshot data."
  (append (magit-record-snapshot-data)
          `((head_branch . ,(string-trim (magit-record--call magit-record-repo
                                                             "branch" "--show-current")))
            (decorated_log . ,(string-trim-right
                               (magit-record--call magit-record-repo "log" "--oneline"
                                                   "-3" "--all" "--decorate"))))))

(defun magit-record-prepare-transient (case category &optional remote)
  "Prepare CASE and attach CATEGORY to each recorded transient snapshot."
  (setq magit-record-data-category category)
  (magit-record-prepare case remote))

(defun magit-record-prepare-push-default (case category)
  "Prepare CASE with origin as remote.pushDefault."
  (magit-record-prepare-transient case category t)
  (setq magit-record-capturing-setup t)
  (unwind-protect
      (magit-record--call magit-record-repo "config" "remote.pushDefault" "origin")
    (setq magit-record-capturing-setup nil)))

(defun magit-record-prepare-no-upstream (case category)
  "Prepare CASE with origin configured but no branch upstream."
  (magit-record-prepare-transient case category t)
  (setq magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record--call magit-record-repo "config" "--unset-all" "branch.main.remote")
        (magit-record--call magit-record-repo "config" "--unset-all" "branch.main.merge"))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-prepare-rejected-push (case category)
  "Prepare CASE with an origin commit unknown to the local worktree."
  (magit-record-prepare-transient case category t)
  (let* ((origin (expand-file-name (concat case "-origin.git") magit-record-root))
         (other (expand-file-name (concat case "-other") magit-record-root)))
    (setq magit-record-capturing-setup t)
    (unwind-protect
        (progn
          (magit-record--call magit-record-root "clone" origin other)
          (let ((magit-record-repo other)
                (magit-record-write-directory t))
            (magit-record-write "remote.txt" "remote\n")
            (magit-record-commit "remote commit")
            (magit-record--call other "push" "origin" "main")))
      (setq magit-record-capturing-setup nil))
    (setq magit-record-capturing-setup t)
    (unwind-protect
        (progn
          (magit-record-write "local.txt" "local\n")
          (magit-record-commit "local commit"))
      (setq magit-record-capturing-setup nil))))

(defun magit-record-buffer-face-data ()
  "Return the current live buffer's text and face runs in recorder coordinates."
  (let ((runs nil) (position (point-min)))
    (while (< position (point-max))
      (let ((next (next-single-property-change position 'face nil (point-max)))
            (face (get-text-property position 'face)))
        (when face
          (push (vector (1- position) (1- next) (format "%S" face)) runs))
        (setq position next)))
    `((text . ,(buffer-substring-no-properties (point-min) (point-max)))
      (faces . ,(vconcat (nreverse runs))))))

(defun magit-record-buffer-face-snapshot-data ()
  "Record the visible Magit buffer's text and face runs for S3 snapshots."
  (append (magit-record-snapshot-data)
          `((buffer_faces . ,(magit-record-buffer-face-data)))))

(defun magit-record-transient-popup-data ()
  "Return the live transient popup's text and face runs, or nil without a popup."
  (let ((buffer (get-buffer " *transient*")))
    (when (and buffer (get-buffer-window buffer))
      (with-current-buffer buffer
        (let ((runs nil) (position (point-min)))
          (while (< position (point-max))
            (let ((next (next-single-property-change position 'face nil (point-max)))
                  (face (get-text-property position 'face)))
              (when face
                (push (vector (1- position) (1- next) (format "%S" face)) runs))
              (setq position next)))
          `((text . ,(buffer-substring-no-properties (point-min) (point-max)))
            (faces . ,(vconcat (nreverse runs)))))))))

(defun magit-record-transient-snapshot-data ()
  "Return common oracle data for a transient snapshot, including the popup it shows."
  (append (magit-record-snapshot-data)
          `((category . ,magit-record-data-category)
            (transient . ,(magit-record-transient-popup-data)))))

(defun magit-record-commit-summary-snapshot-data ()
  "Record the configured commit limit and the face after the 60th summary column."
  (append (magit-record-transient-snapshot-data)
          `((commit_summary_max_length . ,git-commit-summary-max-length)
            (summary_face_at_column_60
             . ,(save-excursion
                  (goto-char (point-min))
                  (move-to-column 60)
                  (format "%S" (get-text-property (point) 'face)))))))

(defun magit-record-remote-snapshot-data ()
  "Record the process buffer alongside remote-operation snapshots."
  (append (magit-record-transient-snapshot-data)
          `((process_buffer . ,(when-let* ((buffer (magit-process-buffer t)))
                                (with-current-buffer buffer
                                  (buffer-substring-no-properties (point-min) (point-max))))))))

(defun magit-record-toggle-commit-all ()
  "Toggle Magit's two-event -a commit infix without recorder markers in between."
  (interactive)
  (execute-kbd-macro (kbd "-a")))

(defun magit-record-open ()
  (let ((default-directory magit-record-repo))
    (magit-status magit-record-repo))
  (setq capture-interactive--target-buffer (current-buffer))
  (recursive-edit))

(defun magit-record-dismiss-warnings ()
  "Remove the recorder's asynchronous *Warnings* display before layout capture."
  (interactive)
  (let ((window (get-buffer-window "*Warnings*" (selected-frame))))
    (when window
      (delete-window window))))

(defun magit-record-split-window ()
  (switch-to-buffer (get-buffer-create " *magit-left*"))
  (split-window-right)
  (other-window 1)
  (switch-to-buffer (get-buffer-create " *magit-right*"))
  (other-window -1))

(defun magit-record-goto (regexp &optional offset)
  (goto-char (point-min))
  (re-search-forward regexp)
  (forward-char (or offset 0)))
(defun magit-record-goto-file () (interactive) (magit-record-goto "^modified   tracked.txt"))
(defun magit-record-goto-unstaged () (interactive) (magit-record-goto "^Unstaged changes"))
(defun magit-record-goto-staged-file () (interactive) (magit-record-goto "^new file   staged.txt"))
(defun magit-record-goto-hunk ()
  (interactive)
  (magit-record-goto-file)
  (magit-section-show (magit-current-section))
  (magit-record-goto "^@@" 3))
(defun magit-record-goto-staged-hunk ()
  (interactive)
  (magit-record-goto-staged-file)
  (magit-section-show (magit-current-section))
  (magit-record-goto "^@@" 3))
(defun magit-record-external-change () (interactive) (magit-record-write "external.txt" "external\n"))
(defun magit-record-wait-for-git ()
  "Wait until Magit's Git editor process for this case has exited."
  (interactive)
  (let ((deadline (+ (float-time) 10)))
    (while (and (< (float-time) deadline)
                (or (and (fboundp 'magit-process-buffer)
                         (process-live-p (get-buffer-process (magit-process-buffer t))))
                    (and (boundp 'magit-this-process)
                         (process-live-p magit-this-process))
                    (cl-some (lambda (process)
                               (and (process-live-p process)
                                    (buffer-live-p (process-buffer process))
                                    (with-current-buffer (process-buffer process)
                                      (string-prefix-p magit-record-repo default-directory))))
                             (process-list))))
      (accept-process-output nil 0.1))
    (when (or (and (fboundp 'magit-process-buffer)
                   (process-live-p (get-buffer-process (magit-process-buffer t))))
              (and (boundp 'magit-this-process) (process-live-p magit-this-process))
              (cl-some (lambda (process)
                         (and (process-live-p process)
                              (buffer-live-p (process-buffer process))
                              (with-current-buffer (process-buffer process)
                                (string-prefix-p magit-record-repo default-directory))))
                       (process-list)))
      (error "Git process still live after cancel"))
    (setq magit-record-captured-git-log (magit-record-log))))
(defun magit-record-log ()
  (string-trim-right (magit-record--call magit-record-repo "log" "--format=%s")))
(defun magit-record-buffer-ends-snapshot-data ()
  "Return S9 mark, command-loop, binding, and message state for this snapshot."
  (let ((position (mark t)))
    `((mark . ,(when position
                 (save-excursion
                   (goto-char position)
                   `((position . ,position)
                     (line . ,(line-number-at-pos))
                     (column . ,(current-column))))))
      (mark_active . ,mark-active)
      (transient_mark_mode . ,transient-mark-mode)
      (region_active . ,(region-active-p))
      (this_command_keys_shift_translated . ,this-command-keys-shift-translated)
      (last_command . ,(format "%S" last-command))
      (this_command . ,(format "%S" this-command))
      (mark_set_message_count
       . ,(cl-count "Mark set" capture-interactive--messages :test #'string=))
      (c_less_binding . ,(format "%S" (key-binding (kbd "C-<"))))
      (c_greater_binding . ,(format "%S" (key-binding (kbd "C->"))))
      ;; The interactive recorder stores messages case-wide; retain the messages
      ;; seen so far on each S9 snapshot as well, including "Mark set".
      (messages . ,(vconcat (reverse capture-interactive--messages))))))

(defun magit-record-snapshot-data ()
  `((git_log . ,(magit-record-log))
    ;; Stored with every snapshot so the generic recorder needs no Magit-only case
    ;; format.  Replayers consume the first snapshot's immutable builder transcript.
    (setup_commands . ,(vconcat (reverse magit-record-setup-commands)))))
(defun magit-record-prepare-rebase (case &optional conflict push-default)
  "Build CASE with local commits and an independently advanced bare origin."
  (setq magit-record-captured-git-log nil
        magit-record-setup-commands nil
        magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record-configure)
        (magit-record-make-repo case t)
        (when push-default
          (magit-record--call magit-record-repo "config" "remote.pushDefault" "origin"))
        (let ((origin (expand-file-name (concat case "-origin.git") magit-record-root))
              (other (expand-file-name (concat case "-other") magit-record-root)))
          (if conflict
              (progn
                (magit-record-write "conflict.txt" "base\n")
                (magit-record-commit "add conflict")
                (magit-record--call magit-record-repo "push" "origin" "main")
                (magit-record-write "conflict.txt" "base\nlocal\n")
                (magit-record-commit "local conflict"))
            (progn
              (magit-record-write "local-1.txt" "local one\n")
              (magit-record-commit "local one")
              (magit-record-write "local-2.txt" "local two\n")
              (magit-record-commit "local two")))
          (magit-record--call magit-record-root "clone" origin other)
          (let ((magit-record-repo other)
                (magit-record-write-directory t))
            (if conflict
                (magit-record-write "conflict.txt" "base\nremote\n")
              (magit-record-write "remote.txt" "remote\n"))
            (magit-record-commit "remote one")
            (magit-record--call other "push" "origin" "main"))
          (magit-record--call magit-record-repo "fetch" "origin")))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-prepare-interactive-rebase (case)
  "Build CASE with exactly three local commits to edit in a todo buffer."
  (setq magit-record-captured-git-log nil
        magit-record-setup-commands nil
        magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record-configure)
        (magit-record-make-repo case)
        (dolist (name '("one" "two" "three"))
          (magit-record-write (concat name ".txt") (concat name "\n"))
          (magit-record-commit name)))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-prepare-ignore (case)
  "Build CASE with an untracked file selected by the ignore commands."
  (magit-record-prepare case)
  (setq magit-record-capturing-setup t)
  (unwind-protect
      (magit-record-write "ignore-me.tmp" "ignore me\n")
    (setq magit-record-capturing-setup nil)))

(defun magit-record-prepare-revert (case)
  "Build CASE with a revertible commit and an unstaged hunk."
  (setq magit-record-captured-git-log nil
        magit-record-setup-commands nil
        magit-record-capturing-setup t)
  (unwind-protect
      (progn
        (magit-record-configure)
        (magit-record-make-repo case)
        (magit-record-write "revert.txt" "first\n")
        (magit-record-commit "add revert file")
        (magit-record-write "revert.txt" "first\nsecond\n")
        (magit-record-commit "add second line")
        (magit-record-write "tracked.txt" "base\nunstaged hunk\n"))
    (setq magit-record-capturing-setup nil)))

(defun magit-record-resolve-conflict ()
  "Resolve the deterministic conflict left by `magit-record-prepare-rebase'."
  (interactive)
  (magit-record-write "conflict.txt" "base\nremote\nlocal\n"))

(defun magit-record-goto-untracked ()
  (interactive)
  (magit-record-goto "^untracked ignore-me.tmp"))

(defun magit-record-goto-revert-hunk ()
  (interactive)
  (magit-record-goto "^modified   tracked.txt")
  (magit-section-show (magit-current-section))
  (magit-record-goto "^@@" 3))

(defun magit-record-goto-conflict ()
  (interactive)
  (magit-record-goto "conflict.txt"))

(defun magit-record-goto-revert-commit ()
  (interactive)
  (magit-record-goto "add second line"))

(defun magit-record-goto-rebase-one ()
  (interactive)
  (magit-record-goto " one$"))

(defun magit-record-rebase-snapshot-data ()
  "Capture status, faces, refs, and setup transcript for every M11 snapshot."
  (append (magit-record-buffer-face-snapshot-data)
          `((mode_line . ,(format-mode-line mode-line-format))
            (decorated_log . ,(string-trim-right
                               (magit-record--call magit-record-repo "log" "--oneline"
                                                   "--all" "--decorate" "-6"))))))

(defun magit-record-rebase-transient-snapshot-data ()
  "Also capture the transient text and faces while a rebase is stopped."
  (append (magit-record-rebase-snapshot-data)
          `((transient . ,(magit-record-transient-popup-data)))))

(defun magit-record-ignore-snapshot-data ()
  "Capture both local and repository ignore files if they exist."
  (append (magit-record-rebase-snapshot-data)
          `((info_exclude . ,(let ((path (expand-file-name ".git/info/exclude" magit-record-repo)))
                               (when (file-exists-p path)
                                 (with-temp-buffer (insert-file-contents path) (buffer-string)))))
            (gitignore . ,(let ((path (expand-file-name ".gitignore" magit-record-repo)))
                            (when (file-exists-p path)
                              (with-temp-buffer (insert-file-contents path) (buffer-string))))))))

(defun magit-record-snapshot-data-cached ()
  `((git_log . ,magit-record-captured-git-log)))

(provide 'magit-support)
