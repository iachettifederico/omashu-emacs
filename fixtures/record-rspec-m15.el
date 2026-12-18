;;; record-rspec-m15.el --- Record RSpec M15 oracle behavior -*- lexical-binding: t; -*-
;; Run under `emacs -Q' with HOME isolated and EMACS_ORACLE_ELPA set.
(require 'cl-lib)
(require 'json)
(require 'package)

(defvar rspec-m15--runs nil)
(defvar rspec-m15--messages nil)

(defun rspec-m15--message (format-string &rest args)
  (when format-string
    (push (apply #'format-message format-string args) rspec-m15--messages)))

(defun rspec-m15--normal (text project screencasts)
  (replace-regexp-in-string
   (regexp-quote screencasts) "<SCREENCASTS>"
   (replace-regexp-in-string (regexp-quote project) "<PROJECT>" (or text "") t t) t t))

(defun rspec-m15--capture-compile (_original command &optional mode name-function highlight-regexp)
  (push `((command . ,command) (directory . ,default-directory)
          (buffer_name . ,(if name-function (funcall name-function mode) "*compilation*")))
        rspec-m15--runs)
  ;; The recorder must never start a real RSpec process.
  (get-buffer-create (if name-function (funcall name-function mode) "*compilation*")))

(defun rspec-m15--invoke (label function project screencasts)
  (setq rspec-m15--runs nil)
  (funcall function)
  (let ((run (car rspec-m15--runs)))
    `((case . ,label)
      (command . ,(rspec-m15--normal (alist-get 'command run) project screencasts))
      (directory . ,(rspec-m15--normal (alist-get 'directory run) project screencasts))
      (buffer_name . ,(alist-get 'buffer_name run)))))

(defun rspec-m15--toggle (path project screencasts)
  (let ((buffer (find-file-noselect path)))
    (with-current-buffer buffer
      (let ((before (buffer-file-name)))
        (rspec-toggle-spec-and-target)
        (let ((target (current-buffer)))
          `((from . ,(rspec-m15--normal before project screencasts))
            (to . ,(rspec-m15--normal (buffer-file-name target) project screencasts))
            (target_exists . ,(file-exists-p (buffer-file-name target)))
            (target_modified . ,(buffer-modified-p target))))))))

(defun rspec-m15--line-faces (project screencasts)
  (let (rows)
    (save-excursion
      (goto-char (point-min))
      (while (not (eobp))
        (let ((start (point)) (end (line-end-position)))
          (push `((text . ,(rspec-m15--normal (buffer-substring-no-properties start end) project screencasts))
                  (face . ,(format "%S" (or (get-text-property start 'font-lock-face)
                                                (get-text-property start 'face)
                                                'default)))) rows))
        (forward-line 1)))
    (vconcat (nreverse rows))))

(defun rspec-m15--error-links (project screencasts)
  (let ((at (point-min)) links)
    (while (< at (point-max))
      (let* ((next (next-single-property-change at 'compilation-message nil (point-max)))
             (message (get-text-property at 'compilation-message)))
        (when message
          (push `((text . ,(buffer-substring-no-properties at next))
                  (type . ,(format "%S" (compilation--message->type message)))) links))
        (setq at next)))
    (vconcat (nreverse links))))

(defun rspec-m15--compilation-record (project screencasts)
  (let* ((default-directory (file-name-as-directory project))
         (output "RSpec output\n2 examples, 0 failures\n\nFailures:\n\n  1) Foo fails\n     Failure/Error: expect(foo).to eq(:bar)\n       expected: :bar\n            got: :foo\n     # ./spec/foo_spec.rb:8:in `block (2 levels) in <top (required)>'\n\nFinished in 0.01 seconds\n2 examples, 1 failure\n\nFailed examples:\n\nrspec ./spec/foo_spec.rb:8 # Foo fails\n")
         (command (format "printf %%s %s" (shell-quote-argument output)))
         (buffer (compilation-start command 'rspec-compilation-mode)))
    (while (get-buffer-process buffer) (accept-process-output (get-buffer-process buffer) 0.1))
    (with-current-buffer buffer
      (compilation--ensure-parse (point-max))
      (font-lock-flush)
      (font-lock-ensure)
      (let ((links (rspec-m15--error-links project screencasts)) jump ret)
        (goto-char (point-min))
        (next-error 1)
        (with-current-buffer (window-buffer (selected-window))
          (setq jump `((buffer . ,(rspec-m15--normal (buffer-name) project screencasts))
                       (file . ,(rspec-m15--normal (or (buffer-file-name) "") project screencasts))
                       (line . ,(line-number-at-pos)))))
        (switch-to-buffer buffer)
        (goto-char (point-min))
        (search-forward "rspec ./spec/foo_spec.rb:8")
        (compile-goto-error)
        (setq ret `((buffer . ,(rspec-m15--normal (buffer-name) project screencasts))
                    (file . ,(rspec-m15--normal (or (buffer-file-name) "") project screencasts))
                    (line . ,(line-number-at-pos))))
        (switch-to-buffer buffer)
        `((buffer_name . ,(buffer-name))
          (mode . ,(symbol-name major-mode))
          (header_footer_and_faces . ,(rspec-m15--line-faces project screencasts))
          (error_links . ,links)
          (next_error . ,jump)
          (ret . ,ret))))))

(defun rspec-m15--kill-record ()
  (setq-default compilation-always-kill t)
  (let ((rspec-m15--messages nil) (buffer (get-buffer-create "*rspec-m15-kill*")))
    (with-current-buffer buffer
      (compilation-mode)
      (let ((process (start-process "rspec-m15-old" buffer "sleep" "60")))
        (advice-add 'message :before #'rspec-m15--message)
        (unwind-protect
            (progn
              ;; Emacs 31 unexpectedly still calls `yes-or-no-p' with the documented
              ;; value t; answer only to complete and preserve that oracle observation.
              (cl-letf (((symbol-function 'yes-or-no-p)
                         (lambda (prompt) (push prompt rspec-m15--messages) t)))
                (let ((compilation-buffer-name-function (lambda (&rest _) "*rspec-m15-kill*")))
                  (compilation-start "printf rerun" 'compilation-mode)))
              `((first_process_live_after_second_run . ,(process-live-p process))
                (messages . ,(vconcat (nreverse rspec-m15--messages)))))
          (advice-remove 'message #'rspec-m15--message)
          (when (process-live-p process) (kill-process process)))))))

(defun rspec-m15-main (output)
  (setq package-user-dir (or (getenv "EMACS_ORACLE_ELPA") (error "EMACS_ORACLE_ELPA is required")))
  (package-initialize)
  (require 'rspec-mode)
  (let* ((project (make-temp-file "rspec-m15-project-" t))
         (screencasts (make-temp-file "rspec-m15-screencasts-" t))
         (foo (expand-file-name "lib/foo.rb" project))
         (foo-spec (expand-file-name "spec/foo_spec.rb" project))
         (bar (expand-file-name "app/models/bar.rb" project))
         (bar-spec (expand-file-name "spec/models/bar_spec.rb" project)))
    (unwind-protect
        (progn
          (dolist (file (list (expand-file-name "Gemfile" project) (expand-file-name ".rspec" project)
                              foo foo-spec bar bar-spec (expand-file-name "Gemfile" screencasts)
                              (expand-file-name "spec/foo_spec.rb" screencasts)
                              (expand-file-name "script/live-typing-rspec" screencasts)))
            (make-directory (file-name-directory file) t)
            (with-temp-file file
              (insert (cond ((string-match-p "foo_spec" file) "RSpec.describe Foo do\n  it 'first' do\n  end\n\n  it 'second' do\n    expect(1).to eq(1)\n  end\nend\n")
                            ((string-match-p "bar_spec" file) "RSpec.describe Bar do\n  it 'works' do\n  end\nend\n")
                            (t "# fixture\n")))))
          (let ((rspec-use-rake-when-possible nil) (rspec-use-zeus-when-possible nil)
                (rspec-use-spring-when-possible nil) (rspec-use-opts-file-when-available t)
                (rspec-command-options "--format documentation") result)
            (advice-add 'compile :around #'rspec-m15--capture-compile)
            (unwind-protect
                (progn
                  (setq result
                        (list
                         (cons 'bundler
                               (with-current-buffer (find-file-noselect foo-spec)
                                 (list (rspec-m15--invoke "verify_file" #'rspec-verify project screencasts)
                                       (progn (goto-char (point-min)) (search-forward "expect(1)")
                                              (rspec-m15--invoke "verify_single" #'rspec-verify-single project screencasts))
                                       (rspec-m15--invoke "verify_all" #'rspec-verify-all project screencasts)
                                       (rspec-m15--invoke "rerun_after_verify" #'rspec-rerun project screencasts)
                                       (progn (setq rspec-last-failed-specs '("spec/foo_spec.rb:8"))
                                              (rspec-m15--invoke "run_last_failed" #'rspec-run-last-failed project screencasts)))))))
                  (let ((rspec-use-bundler-when-possible nil))
                    (push (cons 'without_bundler
                                (with-current-buffer (find-file-noselect foo-spec)
                                  (list (rspec-m15--invoke "verify_file" #'rspec-verify project screencasts)
                                        (rspec-m15--invoke "verify_all" #'rspec-verify-all project screencasts)))) result))
                  (defun rspec-m15--screencasts-advice (original &rest arguments)
                    (if (file-in-directory-p (file-name-as-directory (expand-file-name default-directory)) screencasts)
                        (let ((rspec-use-bundler-when-possible nil)
                              (rspec-spec-command (expand-file-name "script/live-typing-rspec" screencasts)))
                          (apply original arguments))
                      (apply original arguments)))
                  (advice-add 'rspec-runner :around #'rspec-m15--screencasts-advice)
                  (unwind-protect
                      (push (cons 'screencasts
                                  (with-current-buffer (find-file-noselect (expand-file-name "spec/foo_spec.rb" screencasts))
                                    (list (rspec-m15--invoke "verify_file" #'rspec-verify project screencasts)))) result)
                    (advice-remove 'rspec-runner #'rspec-m15--screencasts-advice))
                  (let ((toggles (list (rspec-m15--toggle foo project screencasts)
                                       (rspec-m15--toggle foo-spec project screencasts)
                                       (rspec-m15--toggle bar project screencasts)
                                       (rspec-m15--toggle bar-spec project screencasts)
                                       (rspec-m15--toggle (expand-file-name "lib/missing.rb" project) project screencasts))))
                    (with-temp-file output
                      (let ((json-encoding-pretty-print t))
                        (insert (json-encode `((recording . "rspec-m15")
                                               (commands . ,result)
                                               (toggle . ,toggles)
                                               (compilation . ,(rspec-m15--compilation-record project screencasts))
                                               (compilation_always_kill . ,(rspec-m15--kill-record)))) "\n")))))
              (advice-remove 'compile #'rspec-m15--capture-compile))))
      (delete-directory project t)
      (delete-directory screencasts t)
      (when (getenv "HOME") (delete-directory (getenv "HOME") t)))))

(when noninteractive
  (let ((args command-line-args-left))
    (when (= (length args) 1)
      (setq command-line-args-left nil)
      (rspec-m15-main (expand-file-name (car args))))))
