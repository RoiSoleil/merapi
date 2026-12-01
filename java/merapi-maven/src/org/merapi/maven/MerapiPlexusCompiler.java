package org.merapi.maven;

import javax.inject.Named;
import javax.inject.Singleton;
import javax.tools.JavaCompiler;
import org.codehaus.plexus.compiler.javac.InProcessCompiler;
import org.codehaus.plexus.compiler.javac.JavacCompiler;
import org.codehaus.plexus.compiler.javac.JavaxToolsCompiler;

@Named("merapi")
@Singleton
public class MerapiPlexusCompiler extends JavacCompiler {
    private final InProcessCompiler merapi = new JavaxToolsCompiler() {
        @Override
        protected JavaCompiler newJavaCompiler() {
            try {
                return (JavaCompiler) Class.forName("org.merapi.api.MerapiCompiler", true,
                        MerapiPlexusCompiler.class.getClassLoader()).getConstructor().newInstance();
            } catch (ReflectiveOperationException | LinkageError e) {
                throw new IllegalStateException("Merapi needs Maven to run on Java 21 or later", e);
            }
        }
    };

    @Override
    public String getCompilerId() {
        return "merapi";
    }

    @Override
    protected InProcessCompiler inProcessCompiler() {
        return merapi;
    }
}
