public class Main {
    @SuppressWarnings("unused")
    private int field;

    @SuppressWarnings("unused")
    static void local() {
        String s = null;
    }

    public static void main(String[] args) {
        local();
        System.out.println("compiled");
    }
}
