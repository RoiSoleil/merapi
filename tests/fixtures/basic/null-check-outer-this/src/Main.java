public class Main {
    class Inner {}

    public static void main(String[] args) throws Exception {
        try {
            Main.Inner.class.getDeclaredConstructor(Main.class).newInstance((Object) null);
            System.out.println("no check");
        } catch (java.lang.reflect.InvocationTargetException e) {
            System.out.println(e.getCause().getClass().getName());
        }
    }
}
