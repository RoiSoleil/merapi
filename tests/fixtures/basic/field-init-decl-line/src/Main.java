public class Main {
    @Deprecated
    int z = Integer.parseInt("3");
    private
    static String s = String.valueOf(4);
    final
    int a = Integer.parseInt("1"), b = Integer.parseInt("2");
    @SuppressWarnings("unused")
    java.util.List<String>
        names = java.util.List.of("x");

    Main() {
        System.out.println(z + a + b);
    }

    public static void main(String[] args) {
        System.out.println(new Main().names + s);
    }
}
