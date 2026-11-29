package p;

import org.merapi.testproc.Edit;

@Edit
public class Box {
    /**
     * @deprecated use {@link #fresh()}
     */
    public void old() {
    }

    public int a = 1, twiceB = a + 1;

    public void fresh() {
    }
}
