public class Main {
    static StringBuilder log = new StringBuilder();

    static int returnThroughFinally(int x) {
        try {
            log.append("try;");
            if (x > 0) {
                return x * 2;
            }
            log.append("after-if;");
        } finally {
            log.append("finally;");
        }
        return -1;
    }

    @SuppressWarnings("finally")
    static int finallyOverrides() {
        try {
            return 1;
        } finally {
            return 2;
        }
    }

    static long wideReturn(long v) {
        try {
            return v + 1;
        } finally {
            log.append("wide;");
        }
    }

    static String nestedFinally() {
        StringBuilder sb = new StringBuilder();
        try {
            try {
                sb.append("a");
                return sb.append("b").toString();
            } finally {
                sb.append("c");
            }
        } finally {
            sb.append("d");
            log.append(sb).append(';');
        }
    }

    static int loops() {
        int count = 0;
        outer:
        for (int i = 0; i < 4; i++) {
            for (int j = 0; j < 4; j++) {
                try {
                    if (j == 1) {
                        continue;
                    }
                    if (j == 3) {
                        continue outer;
                    }
                    if (i == 3) {
                        break outer;
                    }
                    count += 10;
                } finally {
                    count++;
                }
            }
        }
        return count;
    }

    static void exceptionThroughFinally() {
        try {
            try {
                throw new IllegalStateException("boom");
            } finally {
                log.append("cleanup;");
            }
        } catch (IllegalStateException e) {
            log.append("caught ").append(e.getMessage()).append(';');
        }
    }

    static int catchAndFinally(String s) {
        int r = 0;
        try {
            r = Integer.parseInt(s);
        } catch (NumberFormatException e) {
            r = -1;
            return r;
        } finally {
            r += 100;
            log.append("r=").append(r).append(';');
        }
        return r;
    }

    static void emptyTry() {
        try {
        } finally {
            log.append("empty;");
        }
        try {
        } catch (RuntimeException e) {
            log.append("never;");
        }
    }

    static int whileTrue() {
        int i = 0;
        while (true) {
            try {
                i++;
                if (i > 3) {
                    break;
                }
            } finally {
                log.append(i);
            }
        }
        log.append(';');
        return i;
    }

    public static void main(String[] args) {
        System.out.println(returnThroughFinally(3));
        System.out.println(returnThroughFinally(-3));
        System.out.println(finallyOverrides());
        System.out.println(wideReturn(41L));
        System.out.println(nestedFinally());
        System.out.println(loops());
        exceptionThroughFinally();
        System.out.println(catchAndFinally("12"));
        System.out.println(catchAndFinally("zz"));
        emptyTry();
        System.out.println(whileTrue());
        System.out.println(log);
    }
}
