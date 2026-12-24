public class Main {
    public static void main(String[] args) throws Exception {
        V v = new V("v", 3);
        v.r().run();
        System.out.println(v.get() + " " + v + " " + new R("r").get());
        System.out.println(Y.of(4) + " " + new Y(2).g() + " " + new Y.In(1, "a").b().length + " " + new Y.Emp().k());
        System.out.println(new Secondary<>(new RuntimeException("q")).message() + " " + Secondary.roundTrip());
    }
}
