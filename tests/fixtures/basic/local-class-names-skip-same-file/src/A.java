class Outer {
    Object o = new Object() {};
    public static void main(String[] args) {
        System.out.println(new Outer().o.getClass().getName());
    }
}
class Outer$1 {}
