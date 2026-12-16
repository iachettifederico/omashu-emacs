((:name "eval print last sexp"
  :before "(+ 1 2)▮"
  :mode lisp-interaction-mode
  :command eval-print-last-sexp)
 (:name "eval last sexp echoes"
  :before "(+ 1 2)▮"
  :mode lisp-interaction-mode
  :command eval-last-sexp)
 (:name "eval defun"
  :before "(defun scratch-recorded-function () 42)\n▮"
  :mode lisp-interaction-mode
  :command eval-defun)
 (:name "eval error"
  :before "(error \"scratch recorded failure\")▮"
  :mode lisp-interaction-mode
  :command eval-last-sexp)
 (:name "eval last sexp with active region"
  :before "(+ 1 2)◆\n(+ 3 4)▮"
  :mode lisp-interaction-mode
  :command eval-last-sexp))
