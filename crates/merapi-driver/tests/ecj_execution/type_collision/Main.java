public class Main {
    public static void main(String[] args) throws Exception {
        for (String name : new String[] {"a.b", "a.b.A"}) {
            Object o = Class.forName(name).getConstructor().newInstance();
            System.out.println(o.getClass());
        }
    }
}
