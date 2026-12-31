import java.io.IOException;
class Z { Y yz = new Y(); }
public class A extends Z {
    Y y2 = new Y();
    void foo() {
        try (this.y2; super.yz; y2) {}
        catch (IOException e) {}
    }
}
class Y implements AutoCloseable { public void close() throws IOException {} }
