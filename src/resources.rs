//! Vulkan allocation lifetime is bounded by the renderer and its device.
use super::Gpu;
use anyhow::{ensure, Context, Result};
use ash::vk;

fn memory(
    g: &Gpu,
    req: vk::MemoryRequirements,
    preferred: vk::MemoryPropertyFlags,
    required: vk::MemoryPropertyFlags,
) -> Result<vk::DeviceMemory> {
    let props = unsafe { g.instance.vk.get_physical_device_memory_properties(g.phys) };
    let find = |flags: vk::MemoryPropertyFlags| {
        (0..props.memory_type_count).find(|&i| {
            req.memory_type_bits & (1 << i) != 0
                && props.memory_types[i as usize]
                    .property_flags
                    .contains(flags)
        })
    };
    let t = find(preferred)
        .or_else(|| find(required))
        .context("No suitable Vulkan memory")?;
    Ok(unsafe {
        g.device.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(t),
            None,
        )?
    })
}

pub(super) struct Buffer<'a> {
    gpu: &'a Gpu,
    pub handle: vk::Buffer,
    alloc: vk::DeviceMemory,
    ptr: *mut u8,
    size: usize,
}
impl<'a> Buffer<'a> {
    pub fn new(gpu: &'a Gpu, size: usize, usage: vk::BufferUsageFlags) -> Result<Self> {
        ensure!(size > 0, "Empty Vulkan buffer");
        let d = &gpu.device;
        unsafe {
            let mut b = Self {
                gpu,
                handle: d.create_buffer(
                    &vk::BufferCreateInfo::default()
                        .size(size as u64)
                        .usage(usage),
                    None,
                )?,
                alloc: vk::DeviceMemory::null(),
                ptr: std::ptr::null_mut(),
                size,
            };
            let host =
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            b.alloc = memory(gpu, d.get_buffer_memory_requirements(b.handle), host, host)?;
            d.bind_buffer_memory(b.handle, b.alloc, 0)?;
            b.ptr = d
                .map_memory(b.alloc, 0, size as u64, vk::MemoryMapFlags::empty())?
                .cast();
            Ok(b)
        }
    }
    pub fn write(&mut self, src: &[u8]) -> Result<()> {
        self.write_at(0, src)
    }
    // Called only after this swapchain image's submission fence signals.
    pub fn write_at(&mut self, offset: usize, src: &[u8]) -> Result<()> {
        ensure!(
            offset <= self.size && src.len() <= self.size - offset,
            "Vertex or texture buffer capacity exceeded"
        );
        unsafe {
            std::ptr::copy_nonoverlapping(src.as_ptr(), self.ptr.add(offset), src.len());
        }
        Ok(())
    }
}
impl Drop for Buffer<'_> {
    fn drop(&mut self) {
        unsafe {
            let d = &self.gpu.device;
            if !self.ptr.is_null() {
                d.unmap_memory(self.alloc);
            }
            d.destroy_buffer(self.handle, None);
            d.free_memory(self.alloc, None);
        }
    }
}

pub(super) struct Image<'a> {
    gpu: &'a Gpu,
    pub handle: vk::Image,
    pub view: vk::ImageView,
    alloc: vk::DeviceMemory,
}
impl<'a> Image<'a> {
    pub fn new(gpu: &'a Gpu, size: vk::Extent2D, depth_format: Option<vk::Format>) -> Result<Self> {
        let (fmt, aspect, usage, preferred_mem) = if let Some(fmt) = depth_format {
            (
                fmt,
                vk::ImageAspectFlags::DEPTH,
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT
                    | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT,
                vk::MemoryPropertyFlags::DEVICE_LOCAL | vk::MemoryPropertyFlags::LAZILY_ALLOCATED,
            )
        } else {
            (
                vk::Format::R8G8B8A8_UNORM,
                vk::ImageAspectFlags::COLOR,
                vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )
        };
        let d = &gpu.device;
        let ci = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(fmt)
            .extent(vk::Extent3D {
                width: size.width,
                height: size.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage);
        unsafe {
            let mut img = Self {
                gpu,
                handle: d.create_image(&ci, None)?,
                view: vk::ImageView::null(),
                alloc: vk::DeviceMemory::null(),
            };
            img.alloc = memory(
                gpu,
                d.get_image_memory_requirements(img.handle),
                preferred_mem,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?;
            d.bind_image_memory(img.handle, img.alloc, 0)?;
            let range = vk::ImageSubresourceRange::default()
                .aspect_mask(aspect)
                .level_count(1)
                .layer_count(1);
            img.view = d.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(img.handle)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(fmt)
                    .subresource_range(range),
                None,
            )?;
            Ok(img)
        }
    }
}
impl Drop for Image<'_> {
    fn drop(&mut self) {
        unsafe {
            let d = &self.gpu.device;
            d.destroy_image_view(self.view, None);
            d.destroy_image(self.handle, None);
            d.free_memory(self.alloc, None);
        }
    }
}

pub(super) struct Atlas<'a> {
    image: Image<'a>,
    pool: vk::DescriptorPool,
    sampler: vk::Sampler,
    pub layout: vk::DescriptorSetLayout,
    pub sets: Vec<vk::DescriptorSet>,
}
impl<'a> Atlas<'a> {
    pub fn new(gpu: &'a Gpu, frames: &[Buffer<'_>]) -> Result<Self> {
        ensure!(!frames.is_empty(), "Empty swapchain");
        let d = &gpu.device;
        let mut a = Self {
            image: Image::new(
                gpu,
                vk::Extent2D {
                    width: 1024,
                    height: 768,
                },
                None,
            )?,
            pool: vk::DescriptorPool::null(),
            sampler: vk::Sampler::null(),
            layout: vk::DescriptorSetLayout::null(),
            sets: vec![],
        };
        unsafe {
            let ty = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
            // One immutable descriptor per eye per image. Each scene block
            // occupies 128 bytes at a 256-byte aligned offset.
            let count = (frames.len() * 2) as u32;
            let uniform = vk::DescriptorType::UNIFORM_BUFFER;
            let sizes = [ty, uniform].map(|ty| vk::DescriptorPoolSize {
                ty,
                descriptor_count: count,
            });
            a.pool = d.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(count)
                    .pool_sizes(&sizes),
                None,
            )?;
            let bindings = [
                vk::DescriptorSetLayoutBinding::default()
                    .binding(0)
                    .descriptor_type(ty)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(1)
                    .descriptor_type(uniform)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            ];
            a.layout = d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            a.sets = d.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(a.pool)
                    .set_layouts(&vec![a.layout; count as usize]),
            )?;
            a.sampler = d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .min_filter(vk::Filter::LINEAR)
                    .mag_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )?;
            let info = [vk::DescriptorImageInfo::default()
                .sampler(a.sampler)
                .image_view(a.image.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            for (i, &set) in a.sets.iter().enumerate() {
                let camera = [vk::DescriptorBufferInfo::default()
                    .buffer(frames[i / 2].handle)
                    .offset((i % 2 * super::EYE_STRIDE) as u64)
                    .range(128)];
                d.update_descriptor_sets(
                    &[
                        vk::WriteDescriptorSet::default()
                            .dst_set(set)
                            .descriptor_type(ty)
                            .image_info(&info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(set)
                            .dst_binding(1)
                            .descriptor_type(uniform)
                            .buffer_info(&camera),
                    ],
                    &[],
                );
            }
        }
        Ok(a)
    }
    pub unsafe fn upload(&self, cmd: vk::CommandBuffer) -> Result<()> {
        let gpu = self.image.gpu;
        let d = &gpu.device;
        let src = crate::ui::atlas_rgba();
        let mut buf = Buffer::new(gpu, src.len(), vk::BufferUsageFlags::TRANSFER_SRC)?;
        buf.write(&src)?;
        d.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let barrier = vk::ImageMemoryBarrier::default()
            .image(self.image.handle)
            .subresource_range(range)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
        d.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[barrier
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)],
        );
        let copy = vk::BufferImageCopy::default()
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1),
            )
            .image_extent(vk::Extent3D {
                width: 1024,
                height: 768,
                depth: 1,
            });
        d.cmd_copy_buffer_to_image(
            cmd,
            buf.handle,
            self.image.handle,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[copy],
        );
        d.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[barrier
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)],
        );
        d.end_command_buffer(cmd)?;
        d.queue_submit(
            gpu.queue,
            &[vk::SubmitInfo::default().command_buffers(&[cmd])],
            vk::Fence::null(),
        )?;
        d.queue_wait_idle(gpu.queue)?;
        d.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
        Ok(())
    }
}
impl Drop for Atlas<'_> {
    fn drop(&mut self) {
        unsafe {
            let d = &self.image.gpu.device;
            d.destroy_descriptor_pool(self.pool, None);
            d.destroy_descriptor_set_layout(self.layout, None);
            d.destroy_sampler(self.sampler, None);
        }
    }
}
