((:name "ivy-read default initial"
  :start (ivy-read "Pick: " '("find-file" "find-file-other-window" "save-buffer" "switch-to-buffer" "kill-buffer" "describe-function" "src/" "src/buffer.rs" "Cargo.toml") :action (lambda (x) (setq capture-interactive--result x)))
  :actions ((:snapshot "initial") (:keys "C-g" :snapshot "after-c-g")))
 (:name "ivy-read default navigation and accept"
  :start (ivy-read "Pick: " '("find-file" "find-file-other-window" "save-buffer" "switch-to-buffer" "kill-buffer" "describe-function" "src/" "src/buffer.rs" "Cargo.toml") :action (lambda (x) (setq capture-interactive--result x)))
  :actions ((:keys "fi" :snapshot "after-fi") (:keys "C-n" :snapshot "after-c-n") (:keys "C-n C-n" :snapshot "after-c-n-c-n") (:keys "C-p" :snapshot "after-c-p") (:keys "RET")))
 (:name "ivy-read default wrap boundaries"
  :start (ivy-read "Pick: " '("find-file" "find-file-other-window" "save-buffer" "switch-to-buffer" "kill-buffer" "describe-function" "src/" "src/buffer.rs" "Cargo.toml") :action (lambda (x) (setq capture-interactive--result x)))
  :actions ((:keys "C-p" :snapshot "c-p-at-top") (:keys "C-n C-n C-n C-n C-n C-n C-n C-n C-n C-n" :snapshot "c-n-past-bottom") (:keys "C-g")))
 (:name "ivy-read default tab unique"
  :start (ivy-read "Pick: " '("find-file" "find-file-other-window" "save-buffer" "switch-to-buffer" "kill-buffer" "describe-function" "src/" "src/buffer.rs" "Cargo.toml") :action (lambda (x) (setq capture-interactive--result x)))
  :actions ((:keys "describe-f" :snapshot "before-tab") (:keys "TAB" :snapshot "after-tab") (:keys "C-g")))
 (:name "ivy-read default tab several"
  :start (ivy-read "Pick: " '("find-file" "find-file-other-window" "save-buffer" "switch-to-buffer" "kill-buffer" "describe-function" "src/" "src/buffer.rs" "Cargo.toml") :action (lambda (x) (setq capture-interactive--result x)))
  :actions ((:keys "fi" :snapshot "before-tab") (:keys "TAB" :snapshot "after-tab") (:keys "C-g")))
 (:name "ivy-read default ret no matches"
  :start (ivy-read "Pick: " '("find-file" "find-file-other-window" "save-buffer" "switch-to-buffer" "kill-buffer" "describe-function" "src/" "src/buffer.rs" "Cargo.toml") :action (lambda (x) (setq capture-interactive--result x)))
  :actions ((:keys "zzz" :snapshot "before-ret") (:keys "RET")))
 (:name "ivy-read custom count format"
  :setup ((setq ivy-count-format "(%d/%d) "))
  :start (ivy-read "Pick: " '("find-file" "find-file-other-window" "save-buffer" "switch-to-buffer" "kill-buffer" "describe-function" "src/" "src/buffer.rs" "Cargo.toml") :action (lambda (x) (setq capture-interactive--result x)))
  :actions ((:snapshot "initial") (:keys "C-g")))
 (:name "M-x ivy prompt"
  :start (call-interactively #'execute-extended-command)
  :actions ((:snapshot "initial") (:keys "C-g")))
 (:name "find-file ivy navigation"
  :setup ((setq default-directory (expand-file-name ".cache/ivy-files/" capture-interactive--root)))
  :start (call-interactively #'find-file)
  :actions ((:snapshot "initial") (:keys "alpha" :snapshot "after-alpha") (:keys "C-g")))
 (:name "find-file enter directory RET"
  :setup ((setq default-directory (expand-file-name ".cache/ivy-files/" capture-interactive--root)))
  :start (call-interactively #'find-file)
  :actions ((:keys "dir" :snapshot "before-ret") (:keys "RET" :snapshot "after-ret") (:keys "C-g")))
 (:name "find-file enter directory TAB"
  :setup ((setq default-directory (expand-file-name ".cache/ivy-files/" capture-interactive--root)))
  :start (call-interactively #'find-file)
  :actions ((:keys "dir" :snapshot "before-tab") (:keys "TAB" :snapshot "after-tab") (:keys "C-g")))
 (:name "find-file DEL empty goes parent"
  :setup ((setq default-directory (expand-file-name ".cache/ivy-files/dir/" capture-interactive--root)))
  :start (call-interactively #'find-file)
  :actions ((:snapshot "initial") (:keys "DEL" :snapshot "after-del") (:keys "C-g")))
 (:name "find-file nonexistent RET"
  :setup ((setq default-directory (expand-file-name ".cache/ivy-files/" capture-interactive--root)))
  :start (call-interactively #'find-file)
  :actions ((:keys "new-name.txt" :snapshot "before-ret") (:keys "RET")))
 (:name "find-file nonexistent C-M-j"
  :setup ((setq default-directory (expand-file-name ".cache/ivy-files/" capture-interactive--root)))
  :start (call-interactively #'find-file)
  :actions ((:keys "new-name-c-m-j.txt" :snapshot "before-c-m-j") (:keys "C-M-j")))
 (:name "switch-to-buffer ivy order"
  :setup ((get-buffer-create "m2-extra-one") (get-buffer-create "m2-extra-two") (get-buffer-create "m2-extra-three"))
  :start (call-interactively #'switch-to-buffer)
  :actions ((:snapshot "initial") (:keys "C-g")))
 (:name "quit modified buffer y"
  :setup ((capture-interactive--make-modified-buffer))
  :start (save-buffers-kill-terminal)
  :actions ((:snapshot "initial") (:keys "y")))
 (:name "quit modified buffer n"
  :setup ((capture-interactive--make-modified-buffer))
  :start (save-buffers-kill-terminal)
  :actions ((:snapshot "initial") (:keys "n" :snapshot "after-n") (:keys "y")))
 (:name "quit modified buffer bang"
  :setup ((capture-interactive--make-modified-buffer))
  :start (save-buffers-kill-terminal)
  :actions ((:snapshot "initial") (:keys "!" :snapshot "after-bang") (:keys "y")))
 (:name "quit modified buffer q"
  :setup ((capture-interactive--make-modified-buffer))
  :start (save-buffers-kill-terminal)
  :actions ((:snapshot "initial") (:keys "q")))
 (:name "quit modified buffer C-g"
  :setup ((capture-interactive--make-modified-buffer))
  :start (save-buffers-kill-terminal)
  :actions ((:snapshot "initial") (:keys "C-g"))))
