public class Main {
    public static void main(String[] args) {
        try {
            new Hidden();
            System.out.println("no error");
        } catch (Error e) {
            System.out.println(e.getMessage());
        }
    }
}
