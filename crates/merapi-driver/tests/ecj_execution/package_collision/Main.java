public class Main {
    public static void main(String[] args) throws Exception {
        for (String name : new String[] {"p.z", "p.z.X"}) {
            try {
                System.out.println(Class.forName(name));
            } catch (ClassNotFoundException e) {
                System.out.println(e);
            }
        }
    }
}
