package p;

public class Main {
    public static void main(String[] args) {
        Box box = new Box();
        box.old();
        System.out.println(box.getA() + " " + box.getTwiceB() + " " + Box.EDITED);
        for (java.lang.reflect.Field f : Box.class.getDeclaredFields()) {
            System.out.println(f.getName());
        }
    }
}
