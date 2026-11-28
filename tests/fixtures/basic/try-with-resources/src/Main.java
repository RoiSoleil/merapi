public class Main {
    static StringBuilder log = new StringBuilder();

    public static void main(String[] args) throws Exception {
        try (Resource a = new Resource("a", false, false)) {
            log.append("body;");
        }
        try (Resource a = new Resource("b", false, false); Resource b = new Resource("c", false, false)) {
            log.append("two;");
        }
        try (Resource a = new Resource("d", true, false)) {
            log.append("body2;");
            throw new IllegalStateException("primary");
        } catch (IllegalStateException e) {
            log.append("caught ").append(e.getMessage());
            for (Throwable s : e.getSuppressed()) {
                log.append(" suppressed ").append(s.getMessage());
            }
            log.append(';');
        } finally {
            log.append("finally;");
        }
        try (Resource a = new Resource("e", true, false)) {
            log.append("body3;");
        } catch (Exception e) {
            log.append("close failed ").append(e.getMessage()).append(';');
        }
        Resource shared = new Resource("f", false, false);
        try (shared) {
            log.append("shared;");
        }
        Resource none = null;
        try (Resource n = none) {
            log.append("null resource;");
        }
        System.out.println(useInLoop());
        System.out.println(returnFromTwr());
        System.out.println(log);
    }

    static int useInLoop() throws Exception {
        int n = 0;
        for (int i = 0; i < 3; i++) {
            try (Resource r = new Resource("loop" + i, false, false)) {
                if (i == 1) {
                    continue;
                }
                n += i;
            }
        }
        return n;
    }

    static String returnFromTwr() throws Exception {
        try (Resource r = new Resource("ret", false, false)) {
            return "returned";
        }
    }
}

class Resource implements AutoCloseable {
    private final String name;
    private final boolean failClose;

    Resource(String name, boolean failClose, boolean unused) {
        this.name = name;
        this.failClose = failClose;
        Main.log.append("open ").append(name).append(';');
    }

    @Override
    public void close() throws Exception {
        Main.log.append("close ").append(name).append(';');
        if (failClose) {
            throw new Exception("close " + name);
        }
    }
}
