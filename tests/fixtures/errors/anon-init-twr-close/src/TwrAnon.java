public class TwrAnon {
    static class Res implements AutoCloseable {
        public void close() throws Exception {
        }
    }

    void f() {
        new Object() {
            {
                try (Res r = new Res()) {
                    System.out.println(r);
                }
            }
        };
    }
}
