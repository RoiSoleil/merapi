public class Main {
    record Member(int i) {
        @Override public int i() { return i + 1; }
    }
    interface HasName { String name(); }
    record Named(String name) implements HasName {
        @Override public String name() { return name.toUpperCase(); }
    }
    public static void main(String[] args) {
        System.out.println(new Member(1).i());
        record Local(int i) {
            @Override public int i() { return i * 10; }
        }
        System.out.println(new Local(2).i());
        HasName n = new Named("ab");
        System.out.println(n.name());
    }
}
