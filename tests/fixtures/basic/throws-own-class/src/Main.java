public class Main extends Exception {
    static void check(boolean b) throws Main { if (b) throw new Main(); }
    static class Inner extends Main {
        void run() throws Inner { throw new Inner(); }
    }
    public static void main(String[] args) {
        try {
            check(true);
        } catch (Main e) {
            System.out.println("self");
        }
        try {
            new Inner().run();
        } catch (Inner e) {
            System.out.println("inner");
        }
    }
}
